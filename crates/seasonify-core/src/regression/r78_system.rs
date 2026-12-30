use std::collections::{BTreeSet, HashSet};

use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, HolidayPolicy, MonitorSelection,
    PrecipitationMode, PresetDefinition, SolarRhythmMode,
};
use crate::geometry::{DesktopObservation, DesktopRectPx};
use crate::packs::SeasonId;
use crate::simulation::{FixedTick, PausePolicy, SimulationWorld};
use crate::traits::DrawTarget;
use crate::world::{CategorySelection, EntityCategory};

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, TaskbarEdge, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    mon_with_taskbar_edge, render_to_surface, render_to_work_area_surface, seed_ground_snow,
    seed_window_snow, step_dt, step_n, win_fullscreen, win_maximized, win_rect,
};

#[test]
fn r_78_kaleidoscope_cycles_through_all_four_seasons_with_handover() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = minimal_system_scene();
        scene.climate_mode = ClimateMode::Kaleidoscope { cycle_minutes: 5 };

        let mut seen_seasons = HashSet::new();
        let mut handover_transitions = 0usize;
        let mut prev_season = world.climate_field().effective_season;

        for _ in 0..6200 {
            let _ = step_dt(&mut world, 0.05, &obs, &prefs, &scene);
            let cf = world.climate_field();
            seen_seasons.insert(cf.effective_season);
            if cf.effective_season != prev_season {
                assert!(
                    cf.in_handover,
                    "seed {seed}: season change {prev_season:?} -> {:?} must enter handover",
                    cf.effective_season
                );
                handover_transitions += 1;
                prev_season = cf.effective_season;
            }
        }
        assert_eq!(seen_seasons.len(), 4, "must visit all 4 seasons");
        assert!(handover_transitions >= 4);
    }
}

#[test]
fn r_79_exiting_sandbox_into_same_season_triggers_handover() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = minimal_system_scene();
        scene.climate_mode = ClimateMode::Sandbox;
        scene.precipitation = PrecipitationMode::Snow;

        for _ in 0..80 {
            let _ = step_dt(&mut world, 0.05, &obs, &prefs, &scene);
        }
        assert!(world.climate_field().is_sandbox);
        assert_eq!(world.climate_field().effective_season, SeasonId::Winter);
        assert!(!world.climate_field().in_handover);

        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Winter,
        };
        let _ = step_n(&mut world, 1, &obs, &prefs, &scene);
        let cf = world.climate_field();
        assert!(!cf.is_sandbox);
        assert_eq!(cf.effective_season, SeasonId::Winter);
        assert!(
            cf.in_handover,
            "seed {seed}: exiting Sandbox into matching season must still trigger handover"
        );
    }
}

#[test]
fn r_80_night_mode_activates_fireflies_awake_owl_and_night_lights() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 200, 320, 1400, 720, true)],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Spring,
        };
        scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
        scene.intensity_pct = 0;
        scene.bird_count = 6;
        scene.layers.titmouse_at_cursor = true;
        scene.layers.taskbar_cleaner = true;
        scene.enabled_creatures = vec![
            "forest.pygmy-owl".to_string(),
            "eurasia.bullfinch".to_string(),
        ];

        let mut saw_tram = false;
        let mut saw_awake_perched_owl = false;
        let mut saw_sleeping_diurnal = false;
        for _ in 0..240 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            assert!(p.night_lights_active());
            assert!(p.entity_count("insect.summer-firefly") > 0);
            saw_tram |= p.entity_count("vehicle.retro-tram") == 1;
            saw_awake_perched_owl |= p
                .entities_of("forest.pygmy-owl")
                .iter()
                .any(|o| !o.airborne && !o.sleeping && o.pose_tag == "perched");
            saw_sleeping_diurnal |= p
                .entities_of("eurasia.bullfinch")
                .iter()
                .any(|b| b.sleeping && b.pose_tag == "sleeping");
            if saw_tram && saw_awake_perched_owl && saw_sleeping_diurnal {
                break;
            }
        }
        assert!(saw_tram && saw_awake_perched_owl && saw_sleeping_diurnal);

        scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
        let day = step_n(&mut world, 5, &obs, &prefs, &scene);
        let pd = FrameProbe::new(&day[0]);
        assert!(!pd.night_lights_active());
        assert_eq!(pd.entity_count("insect.summer-firefly"), 0);
        assert!(
            pd.entities_of("eurasia.bullfinch")
                .iter()
                .all(|b| !b.sleeping)
        );
    }
}

#[test]
fn r_81_negative_left_monitor_and_fullscreen_pause_isolated_to_one_monitor() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let dual = dual_4k_125_and_left_1080p_100();
        let left_win = win_rect(1, -1600, 280, -800, 680, false);

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: dual.clone(),
            windows_front_to_back: vec![left_win.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = PresetDefinition::cozy_winter().spec;

        let f1 = step_n(&mut world, 60, &obs1, &prefs, &scene);
        let p_right_1 = FrameProbe::new(&f1[0]);
        let p_left_1 = FrameProbe::new(&f1[1]);
        assert!(!p_right_1.clear_surface() && !p_left_1.clear_surface());
        assert!(p_left_1.total_particles() > 0);
        assert!(
            p_left_1
                .entities()
                .iter()
                .all(|e| e.pos.x >= -64.0 && e.pos.x <= 1984.0)
        );

        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: dual.clone(),
            windows_front_to_back: vec![win_fullscreen(&dual[0], 2), left_win],
            cursor: None,
        };
        assert!(PausePolicy::evaluate(&dual[0], &obs2, &prefs).fullscreen_window);
        assert!(!PausePolicy::evaluate(&dual[1], &obs2, &prefs).is_paused());

        let f2 = step_n(&mut world, 10, &obs2, &prefs, &scene);
        let p_right_2 = FrameProbe::new(&f2[0]);
        let p_left_2 = FrameProbe::new(&f2[1]);
        assert!(p_right_2.clear_surface());
        assert_eq!(p_right_2.total_particles(), 0);
        assert!(!p_left_2.clear_surface());
        assert!(p_left_2.total_particles() > 0);
    }
}

#[test]
fn r_82_empty_only_monitor_selection_pauses_and_freezes_ticks() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: dual_4k_125_and_left_1080p_100(),
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let mut prefs = AppPreferences::default();
        let scene = PresetDefinition::cozy_winter().spec;

        let _ = step_n(&mut world, 10, &obs, &prefs, &scene);
        let ticks_before = world.ticks_simulated();
        assert_eq!(ticks_before, 10);

        prefs.monitors = MonitorSelection::Only {
            keys: BTreeSet::new(),
        };
        let paused_frames = step_n(&mut world, 25, &obs, &prefs, &scene);
        assert_eq!(paused_frames.len(), 2);
        assert!(FrameProbe::new(&paused_frames[0]).clear_surface());
        assert!(FrameProbe::new(&paused_frames[1]).clear_surface());
        assert_eq!(
            world.ticks_simulated(),
            ticks_before,
            "seed {seed}: empty Only monitor selection must freeze simulated ticks"
        );
    }
}

#[test]
fn r_83_borderless_fullscreen_game_pauses_only_its_own_monitor() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let dual = dual_4k_125_and_left_1080p_100();
        let maximized_ide = win_maximized(&dual[0], 1, false);
        let b = dual[1].bounds;
        let mut borderless_game =
            win_rect(2, b.left + 1, b.top + 1, b.right - 1, b.bottom - 1, true);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: dual.clone(),
            windows_front_to_back: vec![borderless_game.clone(), maximized_ide.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = PresetDefinition::cozy_winter().spec;

        assert!(!PausePolicy::evaluate(&dual[0], &obs, &prefs).is_paused());
        assert!(PausePolicy::evaluate(&dual[1], &obs, &prefs).fullscreen_window);

        let frames = step_n(&mut world, 15, &obs, &prefs, &scene);
        assert!(!FrameProbe::new(&frames[0]).clear_surface());
        assert!(FrameProbe::new(&frames[0]).total_particles() > 0);
        assert!(FrameProbe::new(&frames[1]).clear_surface());
        assert_eq!(FrameProbe::new(&frames[1]).total_particles(), 0);

        borderless_game.is_foreground = false;
        let mut ide_fg = maximized_ide;
        ide_fg.is_foreground = true;
        let obs_unfocused = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: dual,
            windows_front_to_back: vec![ide_fg, borderless_game],
            cursor: None,
        };
        let resumed = step_n(&mut world, 10, &obs_unfocused, &prefs, &scene);
        assert!(!FrameProbe::new(&resumed[0]).clear_surface());
        assert!(!FrameProbe::new(&resumed[1]).clear_surface());
    }
}

#[test]
fn r_84_fixed_tick_rejects_nan_infinite_and_huge_sleep_deltas() {
    assert!(FixedTick::new(1, f32::NAN).is_none());
    assert!(FixedTick::new(1, f32::INFINITY).is_none());
    assert!(FixedTick::new(1, f32::NEG_INFINITY).is_none());
    assert!(FixedTick::new(1, 0.0).is_none());
    assert!(FixedTick::new(1, -0.016).is_none());
    assert!(FixedTick::new(1, 0.25).is_none());
    assert!(FixedTick::new(1, 3600.0).is_none());

    let valid_60 = FixedTick::new(7, FixedTick::HZ_60);
    assert!(valid_60.is_some());
    let valid_cap = FixedTick::new(8, 0.1);
    assert!(valid_cap.is_some());
}

#[test]
fn r_85_disconnecting_monitor_purges_its_entities_cover_and_particles_cleanly() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let dual = dual_4k_125_and_left_1080p_100();
        seed_ground_snow(&mut world, &dual[1], 14.0);

        let obs_dual = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: dual.clone(),
            windows_front_to_back: vec![
                win_rect(1, 240, 260, 1100, 720, true),
                win_rect(2, -1600, 260, -800, 680, false),
            ],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.bird_count = 6;
        scene.category_selections.insert(
            EntityCategory::Pet,
            CategorySelection::Only {
                ids: vec!["pet.ginger-cat".to_string(), "pet.corgi-dog".to_string()],
            },
        );

        let before = step_n(&mut world, 45, &obs_dual, &prefs, &scene);
        assert_eq!(before.len(), 2);
        assert!(FrameProbe::new(&before[1]).total_particles() > 0);
        assert!(FrameProbe::new(&before[1]).total_entity_count() >= 2);
        assert!(FrameProbe::new(&before[1]).taskbar_cover_max_height("snow") > 10.0);

        let obs_single = DesktopObservation {
            seq: 2,
            topology_epoch: 2,
            monitors: vec![dual[0].clone()],
            windows_front_to_back: vec![win_rect(1, 240, 260, 1100, 720, true)],
            cursor: None,
        };
        let single = step_n(&mut world, 30, &obs_single, &prefs, &scene);
        assert_eq!(single.len(), 1);
        let ps = FrameProbe::new(&single[0]);
        assert_eq!(ps.target(), dual[0].id);
        assert_eq!(ps.bird_count(), 6);

        scene.intensity_pct = 0;
        let mut reconnected = dual[1].clone();
        reconnected.bounds.left = -1920;
        let obs_reattach = DesktopObservation {
            seq: 3,
            topology_epoch: 3,
            monitors: vec![dual[0].clone(), reconnected],
            windows_front_to_back: vec![win_rect(1, 240, 260, 1100, 720, true)],
            cursor: None,
        };
        let after = step_n(&mut world, 2, &obs_reattach, &prefs, &scene);
        assert_eq!(after.len(), 2);
        assert!(
            FrameProbe::new(&after[1]).taskbar_cover_max_height("snow") < 0.1,
            "seed {seed}: purged monitor snow must not leak back after reconnect"
        );
    }
}

#[test]
fn r_86_overlay_work_area_and_rendering_never_overlap_taskbar_on_any_edge() {
    for seed in REGRESSION_SEEDS {
        for edge in [
            TaskbarEdge::Bottom,
            TaskbarEdge::Top,
            TaskbarEdge::Left,
            TaskbarEdge::Right,
        ] {
            let mut world = SimulationWorld::new(seed);
            let mon = mon_with_taskbar_edge(edge);
            let Some(tb_rect) = mon.taskbar_rect else {
                panic!("mon_with_taskbar_edge must define taskbar_rect");
            };
            let overlap = DesktopRectPx::new(
                mon.work_area.left.max(tb_rect.left),
                mon.work_area.top.max(tb_rect.top),
                mon.work_area.right.min(tb_rect.right),
                mon.work_area.bottom.min(tb_rect.bottom),
            );
            assert!(
                overlap.is_empty(),
                "work_area must never overlap taskbar on {edge:?}"
            );

            let win = win_rect(1, 220, 260, 920, 680, true);
            seed_ground_snow(&mut world, &mon, 10.0);
            seed_window_snow(&mut world, &mon, &win, 8.0);

            let obs = DesktopObservation {
                seq: 1,
                topology_epoch: 1,
                monitors: vec![mon.clone()],
                windows_front_to_back: vec![win],
                cursor: None,
            };
            let prefs = AppPreferences::default();
            let mut scene = PresetDefinition::new_year().spec;
            scene.holiday_policy = HolidayPolicy::AlwaysOn;
            scene.layers.taskbar_cleaner = false;
            if edge == TaskbarEdge::Bottom {
                scene.intensity_pct = 0;
                scene.bird_count = 0;
                scene.layers.corner_frost = false;
                scene.layers.flora_growth = false;
                scene
                    .category_selections
                    .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
            }

            let frames = step_n(&mut world, 30, &obs, &prefs, &scene);
            let work_surf = render_to_work_area_surface(&frames[0], &mon);
            assert_eq!(
                (work_surf.width_px(), work_surf.height_px()),
                (mon.work_area.width() as u32, mon.work_area.height() as u32)
            );
            assert!(
                work_surf.non_transparent_count(0, 0, work_surf.width_px(), work_surf.height_px())
                    > 400
            );

            if edge == TaskbarEdge::Bottom {
                let full = render_to_surface(&frames[0]);
                assert_eq!(
                    full.non_transparent_count(
                        tb_rect.left as u32,
                        tb_rect.top as u32,
                        tb_rect.right as u32,
                        tb_rect.bottom as u32,
                    ),
                    0,
                    "bottom-taskbar drifts and decor must never bleed into taskbar rect"
                );
            }
        }
    }
}

fn minimal_system_scene() -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.taskbar_cleaner = false;
    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene
}
