mod golden;
mod probe;
mod r01_weather;
mod r11_snow;
mod r24_decor;
mod r29_birds;
mod r45_snowman;
mod r55_vehicles;
mod r60_critters;
mod r71_flora;
mod r78_system;
mod r87_render_packs;

use crate::config::{AppPreferences, ClimateMode, PresetDefinition, SolarRhythmMode, WeatherStyle};
use crate::geometry::{CursorSample, DesktopObservation, DesktopPointPx, WindowInstanceId};
use crate::packs::SeasonId;
use crate::render::RenderThemeId;
use crate::simulation::SimulationWorld;
use crate::traits::DrawTarget;
use crate::world::{CategorySelection, EntityCategory};

use self::probe::{
    FrameProbe, REGRESSION_SEEDS, TaskbarEdge, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    mon_with_taskbar_edge, render_to_surface, step_n, win_fullscreen, win_maximized, win_minimized,
    win_rect,
};

#[test]
fn frame_probe_extracts_entities_cover_decor_and_particles_cleanly() {
    for seed in REGRESSION_SEEDS {
        verify_winter_blizzard_decor_and_icicle_slice(seed);
    }
    verify_summer_night_and_autumn_cover(REGRESSION_SEEDS[0]);
    verify_harness_topologies_and_pause_states();
}

fn verify_winter_blizzard_decor_and_icicle_slice(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mon = mon_1080p_96dpi();
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::new_year().spec;
    scene.weather_style = WeatherStyle::Blizzard;
    scene.intensity_pct = 85;

    let win_id = WindowInstanceId {
        token: 10,
        generation: 1,
    };
    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win_rect(10, 160, 260, 820, 680, true)],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 740, y: 274 },
            observed_ms: 0,
        }),
    };
    let frames = step_n(&mut world, 150, &obs1, &prefs, &scene);
    let probe = FrameProbe::new(&frames[0]);

    assert_winter_frame_basics(&probe, mon.id);
    assert_winter_particles(&probe);
    assert_winter_decor_and_atmosphere(&probe);
    assert_winter_snow_and_entities(&probe, win_id);

    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win_rect(10, 200, 260, 860, 680, true)],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 855, y: 274 },
            observed_ms: 16,
        }),
    };
    let dragged = step_n(&mut world, 1, &obs2, &prefs, &scene);
    assert_winter_drag_and_slice(&FrameProbe::new(&dragged[0]));
}

fn assert_winter_frame_basics(probe: &FrameProbe<'_>, mon_id: crate::geometry::MonitorInstanceId) {
    assert_eq!(probe.target(), mon_id);
    assert_eq!((probe.width_px(), probe.height_px()), (1920, 1080));
    assert_eq!(probe.dpi().x, 96);
    assert_eq!(probe.theme(), RenderThemeId::CompactCozy);
    assert!(!probe.clear_surface());
    assert!(!probe.night_lights_active());
}

fn assert_winter_particles(probe: &FrameProbe<'_>) {
    assert!(probe.total_particles() > 0);
    assert!(probe.particle_count("snow") > 0);
    let snow_particles = probe.particles_of("snow");
    assert_eq!(snow_particles.len(), probe.particle_count("snow"));
    assert!(probe.mean_particle_alpha("snow") > 0.2);
    assert!(snow_particles[0].pos.x.is_finite() && snow_particles[0].alpha > 0.0);
    assert!(snow_particles[0].size > 0.0);
    assert_eq!(probe.particles().len(), probe.total_particles());
}

fn assert_winter_decor_and_atmosphere(probe: &FrameProbe<'_>) {
    assert!(probe.wind_streak_count() > 0);
    assert!(probe.corner_frost_total() > 0.0);
    assert_eq!(probe.garland_count(), 1);
    assert_eq!(probe.icicle_count(), 3);
    assert_eq!(probe.attached_icicle_count(), 3);
    assert_eq!(probe.falling_icicle_count(), 0);
    assert!(probe.max_icicle_length() > 12.0);
}

fn assert_winter_snow_and_entities(probe: &FrameProbe<'_>, win_id: WindowInstanceId) {
    assert!(probe.window_snow_max_height(win_id) > 0.0);
    assert!(probe.window_snow_sum(win_id) > 0.0);
    assert!(probe.window_snow_height_at_x(win_id, 420.0) >= 0.0);
    assert!(probe.taskbar_cover_max_height("snow") > 0.0);
    assert!(probe.taskbar_cover_sum("snow") > 0.0);
    assert!(probe.taskbar_cover_height_at_x("snow", 500.0) >= 0.0);
    assert!(probe.all_drifts_snow_sum() > 0.0);
    assert!(probe.total_entity_count() >= 2);
    assert_eq!(probe.entity_count("flora.spruce-tree"), 1);
    assert_eq!(probe.entities_of("flora.spruce-tree").len(), 1);
}

fn assert_winter_drag_and_slice(probe: &FrameProbe<'_>) {
    assert!(probe.garland_max_horizontal_deflection() > 0.05);
    assert!(probe.falling_icicle_count() >= 1);
    assert_eq!(probe.attached_icicle_count(), 3);
}

fn verify_summer_night_and_autumn_cover(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mon = mon_1080p_96dpi();
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    scene.category_selections.insert(
        EntityCategory::Pet,
        CategorySelection::Only {
            ids: vec!["pet.ginger-cat".to_string(), "pet.corgi-dog".to_string()],
        },
    );

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win_rect(1, 180, 260, 880, 720, true)],
        cursor: None,
    };
    let summer_frames = step_n(&mut world, 90, &obs, &prefs, &scene);
    let sp = FrameProbe::new(&summer_frames[0]);

    assert_summer_night_facts(&sp);
    assert_observed_entities_well_formed(&sp);

    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Autumn,
    };
    scene.layers.taskbar_cleaner = false;
    let autumn_frames = step_n(&mut world, 30, &obs, &prefs, &scene);
    let ap = FrameProbe::new(&autumn_frames[0]);
    assert!(ap.taskbar_cover_max_height("leaves") > 1.0);
}

fn assert_summer_night_facts(sp: &FrameProbe<'_>) {
    assert!(sp.night_lights_active());
    assert!(sp.taskbar_cover_max_height("grass") > 4.0);
    assert!(sp.taskbar_cover_sum("grass") > 50.0);
    assert!(sp.taskbar_cover_height_at_x("grass", 600.0) > 2.0);
    assert!(!sp.entities_with_prefix("insect.").is_empty());
    assert!(sp.storm_cloud_count() <= 4);
    assert!(sp.max_storm_lightning_alpha() >= 0.0);
    assert!(sp.rainbow_count() <= 2);
    assert!(sp.sound_wave_count() <= 8);
}

fn assert_observed_entities_well_formed(sp: &FrameProbe<'_>) {
    for ent in sp.entities() {
        assert!(!ent.catalog_id.is_empty());
        assert!(ent.pos.x.is_finite() && ent.pos.y.is_finite());
        assert!(ent.scale > 0.0 && ent.rotation_rad.is_finite());
        assert!(ent.z_layer >= -32 && ent.emerge_frac >= 0.0);
        assert!(!ent.pose_tag.is_empty());
        let _ = (
            ent.facing_right,
            ent.stage,
            ent.airborne,
            ent.sleeping,
            ent.happy,
            ent.charging,
            ent.sheltered,
            ent.carrying_kind,
            ent.part_count,
        );
    }
}

fn verify_harness_topologies_and_pause_states() {
    let dual = dual_4k_125_and_left_1080p_100();
    assert_eq!(dual.len(), 2);
    let mut world = SimulationWorld::new(77);
    let prefs = AppPreferences::default();
    let scene = PresetDefinition::cozy_winter().spec;

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: dual.clone(),
        windows_front_to_back: vec![
            win_fullscreen(&dual[0], 1),
            win_maximized(&dual[1], 2, false),
            win_minimized(3, -1500, 200, -900, 600),
        ],
        cursor: None,
    };
    let frames = step_n(&mut world, 5, &obs, &prefs, &scene);
    assert_eq!(frames.len(), 2);
    assert!(FrameProbe::new(&frames[0]).clear_surface());
    assert!(!FrameProbe::new(&frames[1]).clear_surface());

    for edge in [
        TaskbarEdge::Bottom,
        TaskbarEdge::Top,
        TaskbarEdge::Left,
        TaskbarEdge::Right,
    ] {
        let edge_mon = mon_with_taskbar_edge(edge);
        let edge_obs = DesktopObservation {
            seq: 2,
            topology_epoch: 2,
            monitors: vec![edge_mon],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let ef = step_n(&mut world, 2, &edge_obs, &prefs, &scene);
        let surf = render_to_surface(&ef[0]);
        assert_eq!((surf.width_px(), surf.height_px()), (1920, 1080));
    }
}
