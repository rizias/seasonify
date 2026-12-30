use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, HolidayPolicy, PrecipitationMode,
    PresetDefinition, SolarRhythmMode, WeatherStyle,
};
use crate::geometry::{CursorSample, DesktopObservation, DesktopPointPx};
use crate::packs::SeasonId;
use crate::simulation::SimulationWorld;
use crate::world::{CategorySelection, EntityCategory};

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, mon_1080p_96dpi, step_n, win_maximized, win_rect,
};

#[test]
fn r_71_spruce_tree_sits_on_window_keeps_stable_anchor_and_toggles_independently() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win1 = win_rect(1, 120, 260, 620, 660, true);
        let win2 = win_rect(2, 740, 320, 1280, 700, false);

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win1.clone(), win2.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.holiday_policy = HolidayPolicy::AlwaysOn;
        scene.layers.spruce_tree = true;
        scene.layers.flora_growth = false;
        scene.bird_count = 2;

        let f1 = step_n(&mut world, 5, &obs1, &prefs, &scene);
        let sp1 = FrameProbe::new(&f1[0]).entities_of("flora.spruce-tree");
        assert_eq!(sp1.len(), 1);
        assert!((sp1[0].pos.y - 260.0).abs() < 1.0);

        let mut win1_bg = win1;
        win1_bg.is_foreground = false;
        let mut win2_fg = win2;
        win2_fg.is_foreground = true;
        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win2_fg.clone(), win1_bg],
            cursor: None,
        };
        let f2 = step_n(&mut world, 5, &obs2, &prefs, &scene);
        let sp2 = FrameProbe::new(&f2[0]).entities_of("flora.spruce-tree");
        assert_eq!(sp2.len(), 1);
        assert!(
            (sp2[0].pos.y - 260.0).abs() < 1.0,
            "seed {seed}: spruce must keep stable window anchor across Alt-Tab"
        );

        let obs3 = DesktopObservation {
            seq: 3,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win2_fg],
            cursor: None,
        };
        let f3 = step_n(&mut world, 5, &obs3, &prefs, &scene);
        let sp3 = FrameProbe::new(&f3[0]).entities_of("flora.spruce-tree");
        assert_eq!(sp3.len(), 1);
        assert!((sp3[0].pos.y - 320.0).abs() < 1.0);

        scene.layers.spruce_tree = false;
        let f_off = step_n(&mut world, 2, &obs3, &prefs, &scene);
        let p_off = FrameProbe::new(&f_off[0]);
        assert_eq!(p_off.entity_count("flora.spruce-tree"), 0);
        assert_eq!(p_off.bird_count(), 2);

        scene.layers.spruce_tree = true;
        let f_on = step_n(&mut world, 2, &obs3, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&f_on[0]).entity_count("flora.spruce-tree"),
            1
        );
    }
}

#[test]
fn r_72_seasonal_and_sakura_trees_require_headroom_and_skip_maximized_windows() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let prefs = AppPreferences::default();
        let mut scene = flora_only_scene(SeasonId::Spring);

        let obs_max = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win_maximized(&mon, 1, true)],
            cursor: None,
        };
        let f_max = step_n(&mut world, 10, &obs_max, &prefs, &scene);
        let p_max = FrameProbe::new(&f_max[0]);
        assert_eq!(p_max.entity_count("flora.sakura-tree"), 0);
        assert_eq!(p_max.entity_count("flora.seasonal-tree"), 0);

        let obs_low = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win_rect(2, 160, 40, 860, 620, true)],
            cursor: None,
        };
        let f_low = step_n(&mut world, 10, &obs_low, &prefs, &scene);
        let p_low = FrameProbe::new(&f_low[0]);
        assert_eq!(p_low.entity_count("flora.sakura-tree"), 0);
        assert_eq!(p_low.entity_count("flora.seasonal-tree"), 0);

        let obs_ok = DesktopObservation {
            seq: 3,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win_rect(3, 160, 240, 960, 700, true)],
            cursor: None,
        };
        let f_ok = step_n(&mut world, 60, &obs_ok, &prefs, &scene);
        let p_ok = FrameProbe::new(&f_ok[0]);
        let sakura = p_ok.entities_of("flora.sakura-tree");
        let seasonal = p_ok.entities_of("flora.seasonal-tree");
        assert_eq!(sakura.len(), 1);
        assert_eq!(seasonal.len(), 1);
        assert!((sakura[0].pos.y - 240.0).abs() < 1.0);
        assert!((seasonal[0].pos.y - 240.0).abs() < 1.0);
        assert!(sakura[0].emerge_frac > 0.5);

        scene.layers.flora_growth = false;
        let f_off = step_n(&mut world, 2, &obs_ok, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&f_off[0]).entity_count("flora.sakura-tree"),
            0
        );
        assert_eq!(
            FrameProbe::new(&f_off[0]).entity_count("flora.seasonal-tree"),
            0
        );
    }
}

#[test]
fn r_73_sakura_sheds_petals_in_spring_and_seasonal_tree_sheds_leaves_in_autumn() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 160, 240, 960, 700, true)],
            cursor: None,
        };
        let prefs = AppPreferences::default();

        let spring_scene = flora_only_scene(SeasonId::Spring);
        let mut saw_petal = false;
        for _ in 0..160 {
            let f = step_n(&mut world, 1, &obs, &prefs, &spring_scene);
            if FrameProbe::new(&f[0]).particle_count("petal") > 0 {
                saw_petal = true;
                break;
            }
        }
        assert!(
            saw_petal,
            "seed {seed}: sakura tree must shed petals in spring"
        );

        let mut autumn_world = SimulationWorld::new(seed);
        let autumn_scene = flora_only_scene(SeasonId::Autumn);
        let mut saw_tree_leaf = false;
        for _ in 0..220 {
            let f = step_n(&mut autumn_world, 1, &obs, &prefs, &autumn_scene);
            let p = FrameProbe::new(&f[0]);
            if let Some(tree) = p.entities_of("flora.seasonal-tree").first() {
                assert_eq!(tree.stage, 3);
            }
            if p.particle_count("leaf") > 0 {
                saw_tree_leaf = true;
                break;
            }
        }
        assert!(
            saw_tree_leaf,
            "seed {seed}: seasonal tree must shed leaves in autumn"
        );
    }
}

#[test]
fn r_74_dandelion_lifecycle_day_night_puff_dispersal_and_six_per_monitor_cap() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = flora_only_scene(SeasonId::Spring);
        scene.layers.seed_dispersal = true;

        let init = step_n(&mut world, 2, &obs, &prefs, &scene);
        let d0 = FrameProbe::new(&init[0]).entities_of("flora.dandelion");
        assert!(d0.iter().any(|d| d.stage == 2));
        let pappus_x = d0.iter().find(|d| d.stage == 3).map_or(500.0, |d| d.pos.x);

        scene.layers.seed_dispersal = false;
        obs.seq += 1;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx {
                x: pappus_x as i32,
                y: 1026,
            },
            observed_ms: 16,
        });
        let blocked = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&blocked[0]).particle_count("seed"), 0);

        scene.layers.seed_dispersal = true;
        let puffed = step_n(&mut world, 2, &obs, &prefs, &scene);
        let pp = FrameProbe::new(&puffed[0]);
        assert!(pp.particle_count("seed") >= 4);
        assert!(
            pp.entities_of("flora.dandelion")
                .iter()
                .any(|d| d.stage == 0)
        );

        obs.seq += 1;
        obs.cursor = None;
        verify_dandelion_night_bud_and_wind_cap(&mut world, &obs, &prefs, &mut scene);
    }
}

fn verify_dandelion_night_bud_and_wind_cap(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &mut EditablePreset,
) {
    scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    let night = step_n(world, 3, obs, prefs, scene);
    assert!(
        FrameProbe::new(&night[0])
            .entities_of("flora.dandelion")
            .iter()
            .any(|d| d.stage == 1)
    );

    scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
    let matured = step_n(world, 250, obs, prefs, scene);
    assert!(
        FrameProbe::new(&matured[0])
            .entities_of("flora.dandelion")
            .iter()
            .all(|d| d.stage >= 2)
    );

    scene.weather_style = WeatherStyle::Blizzard;
    scene.layers.blizzard_wind = true;
    let mut saw_wind_seeds = false;
    let mut max_count = 0usize;
    for _ in 0..1400 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        let count = p.entity_count("flora.dandelion");
        assert!(
            count <= 6,
            "dandelion count per monitor must never exceed 6"
        );
        max_count = max_count.max(count);
        saw_wind_seeds |= p.particle_count("seed") > 0;
    }
    assert!(
        saw_wind_seeds,
        "strong wind must disperse dandelion pappus seeds"
    );
    assert_eq!(max_count, 6);
}

#[test]
fn r_75_berry_bush_berries_are_plucked_by_birds_and_regrow() {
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
        let mut scene = flora_only_scene(SeasonId::Summer);
        scene.bird_count = 16;
        scene.layers.titmouse_at_cursor = true;
        scene.layers.micro_events = true;

        let init = step_n(&mut world, 1, &obs, &prefs, &scene);
        let bush0 = &FrameProbe::new(&init[0]).entities_of("flora.berry-bush")[0];
        assert_eq!(bush0.stage, 6);
        assert_eq!(bush0.part_count, 6);

        let mut plucked_stage = 6u8;
        for _ in 0..700 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let bush = &FrameProbe::new(&f[0]).entities_of("flora.berry-bush")[0];
            if bush.stage < 6 {
                plucked_stage = bush.stage;
                break;
            }
        }
        assert!(
            plucked_stage < 6,
            "seed {seed}: birds must pluck berries from bush"
        );

        scene.bird_count = 0;
        let regrown = step_n(&mut world, 900, &obs, &prefs, &scene);
        let bush_after = &FrameProbe::new(&regrown[0]).entities_of("flora.berry-bush")[0];
        assert!(
            bush_after.stage > plucked_stage,
            "seed {seed}: berry bush must regrow berries ({plucked_stage} -> {})",
            bush_after.stage
        );
    }
}

#[test]
fn r_76_seasonal_grass_and_leaves_cover_trimmed_and_cleared_by_vehicles() {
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

        let mut winter = flora_only_scene(SeasonId::Winter);
        winter.precipitation = PrecipitationMode::Snow;
        let fw = step_n(&mut world, 5, &obs, &prefs, &winter);
        let pw = FrameProbe::new(&fw[0]);
        assert!(pw.taskbar_cover_max_height("grass") <= 0.01);
        assert!(pw.taskbar_cover_max_height("leaves") <= 0.01);

        let mut summer = flora_only_scene(SeasonId::Summer);
        let fs0 = step_n(&mut world, 5, &obs, &prefs, &summer);
        let grass0 = FrameProbe::new(&fs0[0]).taskbar_cover_height_at_x("grass", 360.0);
        assert!(grass0 > 7.5);
        summer.layers.taskbar_cleaner = true;
        let fs1 = step_n(&mut world, 380, &obs, &prefs, &summer);
        let grass1 = FrameProbe::new(&fs1[0]).taskbar_cover_height_at_x("grass", 360.0);
        assert!(grass1 < grass0 - 2.0);

        let mut autumn = flora_only_scene(SeasonId::Autumn);
        let fa0 = step_n(&mut world, 5, &obs, &prefs, &autumn);
        let leaves0 = FrameProbe::new(&fa0[0]).taskbar_cover_height_at_x("leaves", 360.0);
        assert!(leaves0 > 3.2);
        autumn.layers.taskbar_cleaner = true;
        let fa1 = step_n(&mut world, 360, &obs, &prefs, &autumn);
        let leaves1 = FrameProbe::new(&fa1[0]).taskbar_cover_height_at_x("leaves", 360.0);
        assert!(leaves1 < leaves0 - 1.2);
    }
}

#[test]
fn r_77_pinned_out_of_season_sakura_blooms_snow_dusted_in_winter() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 160, 240, 960, 700, true)],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = flora_only_scene(SeasonId::Winter);
        scene.precipitation = PrecipitationMode::Snow;
        scene.intensity_pct = 50;

        let unpinned = step_n(&mut world, 10, &obs, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&unpinned[0]).entity_count("flora.sakura-tree"),
            0
        );

        scene.pinned_out_of_season = vec!["flora.sakura-tree".to_string()];
        let mut saw_petals_in_snow = false;
        for _ in 0..150 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            let sak = p.entities_of("flora.sakura-tree");
            assert_eq!(sak.len(), 1);
            assert_eq!(
                sak[0].stage, 1,
                "winter sakura must render snow-dusted (stage 1)"
            );
            if p.particle_count("petal") > 0 && p.particle_count("snow") > 0 {
                saw_petals_in_snow = true;
                break;
            }
        }
        assert!(saw_petals_in_snow);
    }
}

fn flora_only_scene(season: SeasonId) -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = ClimateMode::Fixed { season };
    scene.precipitation = PrecipitationMode::Off;
    scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
    scene.holiday_policy = HolidayPolicy::Off;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.flora_growth = true;
    scene.layers.spruce_tree = false;
    scene.layers.taskbar_cleaner = false;
    scene
        .category_selections
        .insert(EntityCategory::Flora, CategorySelection::Auto);
    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene
}
