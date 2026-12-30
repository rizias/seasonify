use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, HolidayPolicy, PrecipitationMode,
    PresetDefinition, SolarRhythmMode,
};
use crate::geometry::{
    DesktopObservation, DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, MonitorState,
};
use crate::offscreen::encode_png_rgba;
use crate::packs::SeasonId;
use crate::render::RenderThemeId;
use crate::simulation::SimulationWorld;
use crate::traits::DrawTarget;
use crate::world::{CategorySelection, ContentRegistry, EntityCategory, validate_pack_file};

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    render_into_surface, render_to_surface, seed_ground_snow, seed_window_snow, step_n, win_rect,
};

static TEMP_COUNTER: AtomicU32 = AtomicU32::new(1);

#[test]
fn r_87_mixed_dpi_125_and_100_dual_monitors_with_negative_origin_render_cleanly() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let m_125 = make_small_monitor(1, 0, 800, 480, 120);
        let m_100_neg = make_small_monitor(2, -640, 640, 480, 96);
        let w1 = win_rect(1, 120, 180, 620, 400, true);
        let w2 = win_rect(2, -520, 180, -100, 400, false);
        seed_window_snow(&mut world, &m_125, &w1, 10.0);
        seed_window_snow(&mut world, &m_100_neg, &w2, 10.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![m_125, m_100_neg],
            windows_front_to_back: vec![w1, w2],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::new_year().spec;
        scene.holiday_policy = HolidayPolicy::AlwaysOn;

        let frames = step_n(&mut world, 25, &obs, &prefs, &scene);
        assert_eq!(frames.len(), 2);
        assert_eq!(FrameProbe::new(&frames[0]).dpi().x, 120);
        assert_eq!(FrameProbe::new(&frames[1]).dpi().x, 96);

        let surf_125 = render_to_surface(&frames[0]);
        let surf_100 = render_to_surface(&frames[1]);
        assert_eq!((surf_125.width_px(), surf_125.height_px()), (800, 480));
        assert_eq!((surf_100.width_px(), surf_100.height_px()), (640, 480));
        assert!(surf_125.non_transparent_count(0, 0, 800, 480) > 800);
        assert!(surf_100.non_transparent_count(0, 0, 640, 480) > 600);
    }

    let full_dual = dual_4k_125_and_left_1080p_100();
    let mut world = SimulationWorld::new(REGRESSION_SEEDS[0]);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: full_dual,
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let f = step_n(
        &mut world,
        5,
        &obs,
        &AppPreferences::default(),
        &PresetDefinition::cozy_winter().spec,
    );
    assert_eq!(FrameProbe::new(&f[0]).width_px(), 3840);
    assert_eq!(FrameProbe::new(&f[1]).width_px(), 1920);
}

#[test]
fn r_88_occluded_window_region_stays_transparent_and_clear_surface_wipes_buffer() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = make_small_monitor(1, 0, 640, 480, 96);
        let back = win_rect(1, 80, 220, 560, 400, false);
        let front = win_rect(2, 220, 140, 420, 340, true);
        seed_window_snow(&mut world, &mon, &back, 14.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![front, back],
            cursor: None,
        };
        let mut prefs = AppPreferences::default();
        let scene = bare_drift_only_scene();

        let frames = step_n(&mut world, 5, &obs, &prefs, &scene);
        let mut surf = render_to_surface(&frames[0]);
        assert!(surf.non_transparent_count(95, 200, 205, 221) > 120);
        assert!(surf.non_transparent_count(435, 200, 545, 221) > 120);
        assert_eq!(
            surf.non_transparent_count(235, 200, 405, 221),
            0,
            "seed {seed}: occluded back-window span must remain 100% transparent"
        );

        prefs.user_paused = true;
        let paused = step_n(&mut world, 1, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&paused[0]).clear_surface());
        render_into_surface(&paused[0], &mut surf);
        assert_eq!(surf.non_transparent_count(0, 0, 640, 480), 0);
    }
}

#[test]
fn r_89_compact_cozy_renders_crystal_snowflakes_tapered_drifts_and_window_spruce() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = make_small_monitor(1, 0, 640, 480, 96);
        let win = win_rect(1, 120, 240, 520, 420, true);
        seed_window_snow(&mut world, &mon, &win, 14.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = bare_drift_only_scene();
        scene.theme = RenderThemeId::CompactCozy;
        scene.holiday_policy = HolidayPolicy::AlwaysOn;
        scene.layers.spruce_tree = true;
        scene.intensity_pct = 85;

        let frames = step_n(&mut world, 30, &obs, &prefs, &scene);
        let probe = FrameProbe::new(&frames[0]);
        assert_eq!(probe.theme(), RenderThemeId::CompactCozy);
        assert!(probe.particle_count("snow") > 10);
        let spruces = probe.entities_of("flora.spruce-tree");
        assert_eq!(spruces.len(), 1);

        let surf = render_to_surface(&frames[0]);
        assert!(surf.non_transparent_count(0, 0, 640, 160) > 15);
        let sx = spruces[0].pos.x as u32;
        assert!(surf.non_transparent_count(sx.saturating_sub(24), 175, sx + 24, 238) > 250);

        let mid_crest = surf.non_transparent_count(300, 226, 340, 233);
        let tip_crest = surf.non_transparent_count(514, 226, 520, 231);
        assert!(
            mid_crest > tip_crest,
            "seed {seed}: drift ends must taper smoothly ({mid_crest} vs {tip_crest})"
        );
    }
}

#[test]
fn r_90_pixel_art_handles_extreme_window_coords_and_4k_garland_without_overflow() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon_small = make_small_monitor(1, 0, 640, 360, 96);
        let obs_extreme = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_small],
            windows_front_to_back: vec![
                win_rect(1, -50_000, 160, 50_000, 40_000, true),
                win_rect(2, 80, 200, 560, 330, false),
            ],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::new_year().spec;
        scene.theme = RenderThemeId::PixelArt;
        scene.holiday_policy = HolidayPolicy::AlwaysOn;

        let f_ext = step_n(&mut world, 10, &obs_extreme, &prefs, &scene);
        let s_ext = render_to_surface(&f_ext[0]);
        assert!(s_ext.non_transparent_count(0, 0, 640, 360) > 200);

        let mon_4k = make_small_monitor(2, 0, 3840, 280, 120);
        let obs_4k = DesktopObservation {
            seq: 2,
            topology_epoch: 2,
            monitors: vec![mon_4k],
            windows_front_to_back: vec![win_rect(3, 40, 120, 3800, 250, true)],
            cursor: None,
        };
        let f_4k = step_n(&mut world, 5, &obs_4k, &prefs, &scene);
        assert_eq!(FrameProbe::new(&f_4k[0]).garland_count(), 1);
        let s_4k = render_to_surface(&f_4k[0]);
        assert!(s_4k.non_transparent_count(100, 115, 600, 160) > 100);
        assert!(s_4k.non_transparent_count(1700, 115, 2200, 160) > 100);
        assert!(s_4k.non_transparent_count(3200, 115, 3700, 160) > 100);
    }
}

#[test]
fn r_91_ecosystem_showcases_across_seasons_render_in_cozy_and_pixel_art() {
    for seed in REGRESSION_SEEDS {
        for season in [
            SeasonId::Winter,
            SeasonId::Spring,
            SeasonId::Summer,
            SeasonId::Autumn,
        ] {
            for theme in [RenderThemeId::CompactCozy, RenderThemeId::PixelArt] {
                let surf = render_seasonal_showcase(seed, season, theme);
                assert!(
                    surf.non_transparent_count(0, 0, surf.width_px(), surf.height_px()) > 700,
                    "seed {seed} {season:?} {theme:?} showcase must paint rich visuals"
                );
                if seed == REGRESSION_SEEDS[0] && season == SeasonId::Summer {
                    let png = surf.to_png_over_bg(24, 34, 52);
                    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
                }
            }
        }
    }
}

#[test]
fn r_92_neutral_fluent_theme_renders_all_species_distinctly_from_cozy_and_pixel_art() {
    for seed in REGRESSION_SEEDS {
        for season in [
            SeasonId::Winter,
            SeasonId::Spring,
            SeasonId::Summer,
            SeasonId::Autumn,
        ] {
            let fluent = render_seasonal_showcase(seed, season, RenderThemeId::NeutralFluent);
            let cozy = render_seasonal_showcase(seed, season, RenderThemeId::CompactCozy);
            let pixel = render_seasonal_showcase(seed, season, RenderThemeId::PixelArt);

            assert!(
                fluent.non_transparent_count(0, 0, fluent.width_px(), fluent.height_px()) > 700
            );
            assert_ne!(
                fluent.pixels_bgra(),
                cozy.pixels_bgra(),
                "NeutralFluent must use distinct palette from CompactCozy in {season:?}"
            );
            assert_ne!(
                fluent.pixels_bgra(),
                pixel.pixels_bgra(),
                "NeutralFluent must render distinctly from PixelArt in {season:?}"
            );
        }
    }
}

fn render_seasonal_showcase(
    seed: u64,
    season: SeasonId,
    theme: RenderThemeId,
) -> crate::offscreen::SoftwareSurface {
    let mut world = SimulationWorld::new(seed);
    let mon = make_small_monitor(1, 0, 720, 420, 96);
    let win = win_rect(1, 80, 160, 640, 340, true);
    if season == SeasonId::Winter {
        seed_ground_snow(&mut world, &mon, 16.0);
        seed_window_snow(&mut world, &mon, &win, 10.0);
    }
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::new_year().spec;
    scene.theme = theme;
    scene.climate_mode = ClimateMode::Fixed { season };
    scene.holiday_policy = HolidayPolicy::AlwaysOn;
    scene.solar_rhythm = if season == SeasonId::Spring {
        SolarRhythmMode::AlwaysEvening
    } else {
        SolarRhythmMode::AlwaysDay
    };
    scene.bird_count = 6;
    scene.layers.flora_growth = true;
    scene.layers.spruce_tree = true;
    scene.layers.taskbar_cleaner = true;
    scene.layers.storm_cloud = true;
    scene.category_selections.insert(
        EntityCategory::Pet,
        CategorySelection::Only {
            ids: vec!["pet.ginger-cat".to_string(), "pet.corgi-dog".to_string()],
        },
    );

    let frames = step_n(&mut world, 35, &obs, &prefs, &scene);
    assert_eq!(FrameProbe::new(&frames[0]).theme(), theme);
    render_to_surface(&frames[0])
}

#[test]
fn r_93_built_in_packs_parse_cleanly_and_resolve_distinct_regional_rosters() {
    let reg = ContentRegistry::with_built_ins();
    assert!(reg.pack_summaries().len() >= 4);
    assert!(reg.pack_summaries().iter().all(|p| p.built_in));
    assert!(reg.stats().entities_total >= 32);

    let ru = reg.resolve_active_birds("RU", SeasonId::Winter, &[]);
    let us = reg.resolve_active_birds("US", SeasonId::Winter, &[]);
    let jp = reg.resolve_active_birds("JP", SeasonId::Winter, &[]);
    let gb = reg.resolve_active_birds("GB", SeasonId::Winter, &[]);

    assert_eq!(ru.first().map(String::as_str), Some("eurasia.bullfinch"));
    assert!(ru.iter().any(|id| id == "eurasia.waxwing"));
    assert!(matches!(
        us.first().map(String::as_str),
        Some("na.cardinal" | "na.blue-jay")
    ));
    assert!(us.iter().any(|id| id == "na.blue-jay"));
    assert_eq!(jp.first().map(String::as_str), Some("jp.shima-enaga"));
    assert_eq!(gb.first().map(String::as_str), Some("europe.robin"));

    let leads: BTreeSet<&str> = [
        ru[0].as_str(),
        us[0].as_str(),
        jp[0].as_str(),
        gb[0].as_str(),
    ]
    .into_iter()
    .collect();
    assert_eq!(leads.len(), 4);
}

#[test]
fn r_94_external_json_pack_adds_custom_bird_and_rejects_invalid_hex_color() {
    let dir = unique_temp_pack_dir("r94");
    let good_json = sample_kookaburra_pack_json("#F4EFE6");
    let good_path = dir.join("kookaburra.pack.json");
    assert!(std::fs::write(&good_path, &good_json).is_ok());

    let Ok(report) = validate_pack_file(&good_path) else {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("valid external pack must pass validate_pack_file");
    };
    assert_eq!(report.pack_id, "user-tropical-winter");
    assert_eq!(report.entities_count, 1);

    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    let au = reg.resolve_active_birds("AU", SeasonId::Winter, &[]);
    assert_eq!(au.first().map(String::as_str), Some("custom.kookaburra"));

    let arc_reg = Arc::new(reg);
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        world.set_content_registry(Arc::clone(&arc_reg));
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let mut prefs = AppPreferences {
            region_code: "AU".to_string(),
            ..Default::default()
        };
        prefs.weather.auto_detect_region = false;
        prefs.weather.country_code = "AU".to_string();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.bird_count = 3;
        scene.enabled_creatures = vec!["custom.kookaburra".to_string()];

        let f = step_n(&mut world, 5, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&f[0]).entity_count("custom.kookaburra"), 3);
    }

    let bad_path = dir.join("bad_hex.pack.json");
    assert!(std::fs::write(&bad_path, sample_kookaburra_pack_json("not-a-hex")).is_ok());
    assert!(validate_pack_file(&bad_path).is_err());
    let (_, bad_warnings) = ContentRegistry::load_with_dir(&dir);
    assert!(!bad_warnings.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn r_95_pack_security_blocks_builtin_spoofing_resolves_aliases_and_caps_warnings() {
    let builtin = ContentRegistry::with_built_ins();
    let aliased = builtin.resolve_active_birds(
        "RU",
        SeasonId::Winter,
        &[
            "BULLFINCH".to_string(),
            "blue_jay".to_string(),
            "shimaEnaga".to_string(),
        ],
    );
    assert_eq!(
        aliased,
        vec![
            "eurasia.bullfinch".to_string(),
            "na.blue-jay".to_string(),
            "jp.shima-enaga".to_string(),
        ]
    );

    let dir = unique_temp_pack_dir("r95");
    let id_spoof = dir.join("builtin-spoof.pack.json");
    let id_spoof_json = r##"{
      "schemaVersion": 3,
      "packId": "builtin-spoof",
      "version": "1.0.0",
      "names": {"en": "Spoof", "ru": "Подделка"},
      "entities": []
    }"##;
    assert!(std::fs::write(&id_spoof, id_spoof_json).is_ok());
    assert!(validate_pack_file(&id_spoof).is_err());

    let flag_spoof = dir.join("user-flag-spoof.pack.json");
    let mut flag_json = sample_kookaburra_pack_json("#F4EFE6");
    flag_json = flag_json.replace(
        "\"version\": \"1.0.0\",",
        "\"version\": \"1.0.0\", \"builtIn\": true,",
    );
    assert!(std::fs::write(&flag_spoof, flag_json).is_ok());

    for idx in 0..24u32 {
        assert!(std::fs::write(dir.join(format!("broken_{idx:02}.pack.json")), "{bad").is_ok());
    }

    let (loaded, warnings) = ContentRegistry::load_with_dir(&dir);
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        warnings.len() <= 16,
        "warnings must be capped <= 16, got {}",
        warnings.len()
    );
    assert!(warnings.iter().any(|w| w.contains("more pack warning")));
    let flag_summary = loaded
        .pack_summaries()
        .iter()
        .find(|p| p.pack_id == "user-tropical-winter");
    assert!(flag_summary.is_some_and(|s| !s.built_in));
    assert!(
        !loaded
            .pack_summaries()
            .iter()
            .any(|p| p.pack_id == "builtin-spoof")
    );
}

#[test]
fn r_96_external_pack_entity_executes_behavior_rules_and_on_fail_effect() {
    let dir = unique_temp_pack_dir("r96");
    let json = r##"{
      "schemaVersion": 3,
      "packId": "r96-fail-rule-pack",
      "version": "1.0.0",
      "names": {"en": "Fail Rule Pack", "ru": "Пак неудачи"},
      "entities": [{
        "id": "critter.custom-fox",
        "category": "groundCritter",
        "tags": ["critter", "forager"],
        "names": {"en": "Little Fox", "ru": "Лисёнок"},
        "seasons": ["summer"],
        "spawn": {"count": 1, "seasons": ["summer"]},
        "zLayer": 6,
        "locomotion": { "kind": "walker", "walkSpeedDipS": 54.0, "runSpeedDipS": 120.0, "maxJumpGapDip": 80.0 },
        "visual": { "kind": "proceduralRig", "rigId": "builtin.meadow-frog" },
        "behaviors": [{
          "id": "fox-missing-hunt",
          "priority": 120,
          "cooldownSec": 1.0,
          "maxDurationSec": 5.0,
          "when": { "kind": "always" },
          "action": { "kind": "approachAndInteract", "targetTag": "missing:prey", "stopDistDip": 16.0, "clip": "builtin.meadow-frog.rest" },
          "onFail": [{ "kind": "visualWaveArc", "colorHex": "#FFE066", "rings": 3 }]
        }]
      }]
    }"##;
    let pack_path = dir.join("fox.pack.json");
    assert!(std::fs::write(&pack_path, json).is_ok());
    assert!(validate_pack_file(&pack_path).is_ok());
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(warnings.is_empty());

    let arc_reg = Arc::new(reg);
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        world.set_content_registry(Arc::clone(&arc_reg));
        let obs = single_pack_obs();
        let prefs = AppPreferences::default();
        let mut scene = summer_pack_scene();
        scene.category_selections.insert(
            EntityCategory::GroundCritter,
            CategorySelection::Only {
                ids: vec!["critter.custom-fox".to_string()],
            },
        );

        let mut saw_fox = false;
        let mut saw_fail_wave = false;
        for _ in 0..30 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            saw_fox |= p.entity_count("critter.custom-fox") == 1;
            saw_fail_wave |= p.sound_wave_count() > 0;
            if saw_fox && saw_fail_wave {
                break;
            }
        }
        assert!(saw_fox && saw_fail_wave);
    }
}

#[test]
fn r_97_multi_tick_approach_and_interact_drops_physical_prop_under_gravity() {
    let dir = unique_temp_pack_dir("r97");
    let json = r##"{
      "schemaVersion": 3,
      "packId": "r97-approach-prop-pack",
      "version": "1.0.0",
      "names": {"en": "Approach & Acorn", "ru": "Охота и жёлудь"},
      "rigs": [{
        "id": "custom.acorn.rig",
        "defaultPalette": {"primary": "#8F5C34", "cap": "#5A3820"},
        "bones": [{"name": "root", "pivot": [0, 0], "shapes": [
          {"shape": "ellipse", "cx": 0, "cy": -3.5, "rx": 3.2, "ry": 3.6, "colorSlot": "primary"},
          {"shape": "roundedRect", "x": -3.6, "y": -7.4, "w": 7.2, "h": 2.6, "radius": 1.2, "colorSlot": "cap"}
        ]}]
      }],
      "entities": [{
        "id": "critter.acorn-hedgehog",
        "category": "groundCritter",
        "names": {"en": "Hedgehog", "ru": "Ёжик"},
        "seasons": ["summer"],
        "spawn": {"count": 1, "seasons": ["summer"]},
        "zLayer": 9,
        "locomotion": { "kind": "walker", "walkSpeedDipS": 110.0, "runSpeedDipS": 180.0, "maxJumpGapDip": 40.0 },
        "visual": { "kind": "proceduralRig", "rigId": "builtin.meadow-hare" },
        "behaviors": [{
          "id": "seek-worm-drop-acorn",
          "priority": 140,
          "cooldownSec": 3.0,
          "maxDurationSec": 12.0,
          "when": { "kind": "nearEntityWithTag", "tag": "prey:worm", "radiusDip": 1800.0 },
          "action": { "kind": "approachAndInteract", "targetTag": "prey:worm", "stopDistDip": 28.0, "clip": "builtin.meadow-hare.rest" },
          "onComplete": [{"kind": "spawnChild", "entity": "prop.acorn", "offsetDip": [0, -14], "velocityDipS": [24, -38], "count": 1}]
        }]
      }, {
        "id": "prop.acorn", "category": "prop", "names": {"en": "Acorn", "ru": "Жёлудь"},
        "tags": ["debris:ground", "prop:acorn", "acorn"], "sizeDip": [8, 8], "zLayer": 6,
        "flags": {"evictable": true, "persistent": false, "internal": true},
        "spawn": {"count": 0, "enter": {"kind": "fromParent"}},
        "locomotion": {"kind": "ballistic", "gravityDipS2": 520, "drag": 0.05, "bounce": 0, "spin": 135, "restOnSurface": true},
        "visual": {"kind": "proceduralRig", "rigId": "custom.acorn.rig"}
      }]
    }"##;
    let pack_path = dir.join("hedgehog.pack.json");
    assert!(std::fs::write(&pack_path, json).is_ok());
    assert!(validate_pack_file(&pack_path).is_ok());
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(warnings.is_empty());

    let arc_reg = Arc::new(reg);
    for seed in REGRESSION_SEEDS {
        verify_hedgehog_approaches_and_drops_acorn(seed, Arc::clone(&arc_reg));
    }
}

fn verify_hedgehog_approaches_and_drops_acorn(seed: u64, reg: Arc<ContentRegistry>) {
    let mut world = SimulationWorld::new(seed);
    world.set_content_registry(reg);
    let obs = single_pack_obs();
    let prefs = AppPreferences::default();
    let mut scene = summer_pack_scene();
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec![
                "critter.earthworm".to_string(),
                "critter.acorn-hedgehog".to_string(),
            ],
        },
    );

    let mut start_x: Option<f32> = None;
    let mut moved = false;
    let mut first_acorn_y: Option<f32> = None;
    let mut max_acorn_y = 0.0_f32;

    for _ in 0..420 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        if let Some(h) = p.entities_of("critter.acorn-hedgehog").first() {
            let sx = *start_x.get_or_insert(h.pos.x);
            moved |= (h.pos.x - sx).abs() > 8.0;
        }
        if let Some(acorn) = p.entities_of("prop.acorn").first() {
            let _ = first_acorn_y.get_or_insert(acorn.pos.y);
            max_acorn_y = max_acorn_y.max(acorn.pos.y);
        }
    }
    let Some(y0) = first_acorn_y else {
        panic!("seed {seed}: hedgehog must drop prop.acorn on completing interaction");
    };
    assert!(
        moved,
        "seed {seed}: hedgehog must walk across ticks toward target"
    );
    assert!(
        max_acorn_y > y0 + 4.0,
        "seed {seed}: dropped acorn must fall downward under gravity ({y0} -> {max_acorn_y})"
    );
}

#[test]
fn r_98_custom_procedural_rig_and_animated_spritesheet_entities_render_honestly() {
    let dir = unique_temp_pack_dir("r98");
    write_two_frame_beetle_png(&dir.join("beetle_strip.png"));
    let pack_path = dir.join("visuals.pack.json");
    assert!(std::fs::write(&pack_path, rig_and_sprite_pack_json()).is_ok());

    let Ok(report) = validate_pack_file(&pack_path) else {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("custom rig + spritesheet pack must validate");
    };
    assert_eq!(report.rigs_count, 1);
    assert_eq!(report.atlases_checked, 1);

    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(warnings.is_empty());

    let arc_reg = Arc::new(reg);
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        world.set_content_registry(Arc::clone(&arc_reg));
        let obs = single_pack_obs();
        let prefs = AppPreferences::default();
        let mut scene = summer_pack_scene();
        scene.category_selections.insert(
            EntityCategory::GroundCritter,
            CategorySelection::Only {
                ids: vec!["critter.red-panda".to_string()],
            },
        );
        scene.category_selections.insert(
            EntityCategory::Insect,
            CategorySelection::Only {
                ids: vec!["insect.pixel-beetle".to_string()],
            },
        );

        let mut seen_cols = BTreeSet::new();
        let mut last_frame = None;
        for _ in 0..36 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            let pandas = p.entities_of("critter.red-panda");
            let beetles = p.entities_of("insect.pixel-beetle");
            assert_eq!(pandas.len(), 1);
            assert_eq!(pandas[0].pose_tag, "rig");
            assert_eq!(beetles.len(), 1);
            assert_eq!(beetles[0].pose_tag, "sprite");
            seen_cols.insert(beetles[0].stage);
            last_frame = f.into_iter().next();
        }
        assert!(seen_cols.contains(&0) && seen_cols.contains(&1));

        let Some(frame) = last_frame else {
            panic!("expected rendered frame");
        };
        let p = FrameProbe::new(&frame);
        let panda_x = p.entities_of("critter.red-panda")[0].pos.x as u32;
        let beetle_x = p.entities_of("insect.pixel-beetle")[0].pos.x as u32;
        let surf = render_to_surface(&frame);
        assert!(
            surf.non_transparent_count(panda_x.saturating_sub(24), 400, panda_x + 24, 445) > 40
        );
        assert!(
            surf.non_transparent_count(beetle_x.saturating_sub(20), 405, beetle_x + 20, 445) > 40
        );
    }
}

#[test]
fn r_99_atomic_hot_reload_preserves_last_good_pack_on_error_until_deleted() {
    let dir = unique_temp_pack_dir("r99");
    let pack_path = dir.join("live-edit.pack.json");
    let valid_json = r##"{
      "schemaVersion": 3,
      "packId": "live-edit-otter-pack",
      "version": "1.0.0",
      "names": {"en": "Otter Pack", "ru": "Выдра"},
      "entities": [{
        "id": "critter.hot-otter",
        "category": "groundCritter",
        "names": {"en": "Otter", "ru": "Выдра"},
        "seasons": ["summer"],
        "spawn": {"count": 1, "seasons": ["summer"]},
        "zLayer": 6,
        "locomotion": { "kind": "walker", "walkSpeedDipS": 45.0, "runSpeedDipS": 90.0, "maxJumpGapDip": 30.0 },
        "visual": { "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }
      }]
    }"##;
    assert!(std::fs::write(&pack_path, valid_json).is_ok());

    let mut last_good = HashMap::new();

    let (reg1, w1) = ContentRegistry::load_with_dir_atomic(&dir, &mut last_good);
    assert!(w1.is_empty());
    assert!(
        reg1.catalog_summaries()
            .iter()
            .any(|s| s.id == "critter.hot-otter")
    );

    assert!(std::fs::write(&pack_path, "{ syntax error while author types").is_ok());
    let (reg2, w2) = ContentRegistry::load_with_dir_atomic(&dir, &mut last_good);
    assert!(!w2.is_empty());
    assert!(
        reg2.catalog_summaries()
            .iter()
            .any(|s| s.id == "critter.hot-otter"),
        "atomic hot reload must retain last-known-good pack on syntax error"
    );

    assert!(std::fs::remove_file(&pack_path).is_ok());
    let (reg3, w3) = ContentRegistry::load_with_dir_atomic(&dir, &mut last_good);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(w3.is_empty());
    assert!(
        !reg3
            .catalog_summaries()
            .iter()
            .any(|s| s.id == "critter.hot-otter"),
        "deleted pack file must be evicted from hot-reload cache"
    );
}

#[test]
fn r_100_content_registry_provides_catalog_summaries_and_valid_png_previews() {
    let reg = ContentRegistry::with_built_ins();
    let summaries = reg.catalog_summaries();
    assert!(summaries.len() >= 32);
    for expected in [
        "eurasia.bullfinch",
        "forest.woodpecker",
        "critter.mischief-goose",
        "pet.corgi-dog",
        "flora.sakura-tree",
        "vehicle.winter-snowplow",
    ] {
        let found = summaries.iter().find(|s| s.id == expected);
        assert!(
            found.is_some_and(|s| !s.names["ru"].is_empty() && !s.names["en"].is_empty()),
            "catalog_summaries missing {expected}"
        );
    }

    let ids = vec![
        "eurasia.bullfinch".to_string(),
        "forest.woodpecker".to_string(),
        "critter.mischief-goose".to_string(),
        "critter.meadow-frog".to_string(),
        "pet.ginger-cat".to_string(),
        "flora.sakura-tree".to_string(),
        "vehicle.winter-snowplow".to_string(),
        "vehicle.retro-tram".to_string(),
    ];
    let previews = reg.get_previews_batch(&ids);
    assert_eq!(previews.len(), 8);
    for prev in &previews {
        assert!(prev.width_px >= 32 && prev.height_px >= 32);
        assert!(
            prev.png_base64.starts_with("iVBORw0KGgo"),
            "preview for {} must encode a valid PNG header",
            prev.entity_id
        );
    }
}

fn make_small_monitor(id: u32, left: i32, w: i32, h: i32, dpi: u32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id),
        display_key: DisplayKey(format!("M-{id}")),
        friendly_name: format!("Mon {id}"),
        bounds: DesktopRectPx::new(left, 0, left + w, h),
        work_area: DesktopRectPx::new(left, 0, left + w, h - 40),
        taskbar_rect: Some(DesktopRectPx::new(left, h - 40, left + w, h)),
        dpi: Dpi { x: dpi, y: dpi },
    }
}

fn bare_drift_only_scene() -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.holiday_policy = HolidayPolicy::Off;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.corner_frost = false;
    scene.layers.spruce_tree = false;
    scene.layers.holiday_garlands = false;
    scene.layers.icicles_and_shards = false;
    scene.layers.flora_growth = false;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Disabled);
    scene
        .category_selections
        .insert(EntityCategory::Insect, CategorySelection::Disabled);
    scene
}

fn summer_pack_scene() -> EditablePreset {
    let mut scene = bare_drift_only_scene();
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.precipitation = PrecipitationMode::Off;
    scene.layers.micro_events = true;
    scene
}

fn single_pack_obs() -> DesktopObservation {
    DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_small_monitor(1, 0, 800, 480, 96)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    }
}

fn unique_temp_pack_dir(tag: &str) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("seasonify_reg_{tag}_{}_{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    dir
}

fn write_two_frame_beetle_png(path: &Path) {
    let mut rgba = vec![0u8; 32 * 16 * 4];
    for y in 2..14usize {
        for x in 2..14usize {
            let o0 = (y * 32 + x) * 4;
            rgba[o0..o0 + 4].copy_from_slice(&[235, 85, 45, 255]);
            let o1 = (y * 32 + (x + 16)) * 4;
            rgba[o1..o1 + 4].copy_from_slice(&[45, 185, 235, 255]);
        }
    }
    let png = encode_png_rgba(32, 16, &rgba);
    assert!(std::fs::write(path, png).is_ok());
}

fn sample_kookaburra_pack_json(breast_hex: &str) -> String {
    format!(
        r##"{{
          "schemaVersion": 3,
          "packId": "user-tropical-winter",
          "names": {{"en": "Australia", "ru": "Австралия"}},
          "version": "1.0.0",
          "regions": ["AU"],
          "seasons": ["winter", "summer"],
          "rigs": [{{
            "id": "custom.kookaburra.rig",
            "defaultPalette": {{"breast": "{breast_hex}", "wingBar": "#8CC6E8"}},
            "bones": [{{"name": "body", "pivot": [0, 0], "shapes": [
              {{"shape": "ellipse", "cx": 0, "cy": -8, "rx": 10, "ry": 7, "colorSlot": "breast"}},
              {{"shape": "ellipse", "cx": -3, "cy": -8, "rx": 6, "ry": 3, "colorSlot": "wingBar"}}
            ]}}]
          }}],
          "entities": [{{
            "id": "custom.kookaburra",
            "names": {{"en": "Kookaburra", "ru": "Кукабарра"}},
            "regionLabels": {{"en": "Australia", "ru": "Австралия"}},
            "regions": ["AU"],
            "seasons": ["winter", "summer"],
            "category": "bird",
            "tags": ["bird", "songbird", "flocking"],
            "sizeDip": [28, 22], "scaleRange": [0.94, 1.06], "zLayer": 10,
            "spawn": {{"count": 1, "seasons": ["winter", "summer"]}},
            "locomotion": {{"kind": "percher", "hopSpeedDipS": 110, "flightSpeedDipS": 210, "canClingVertical": false, "affectedByWind": 0.75}},
            "visual": {{"kind": "proceduralRig", "rigId": "custom.kookaburra.rig"}}
          }}]
        }}"##
    )
}

fn rig_and_sprite_pack_json() -> &'static str {
    r##"{
      "schemaVersion": 3,
      "packId": "r98-rig-and-sprite-pack",
      "version": "1.0.0",
      "names": {"en": "Rig & Sprite", "ru": "Риг и спрайт"},
      "rigs": [{
        "id": "custom.red-panda.rig",
        "defaultPalette": { "fur": "#D95B2B", "tail": "#4A2518" },
        "bones": [
          { "name": "body", "pivot": [0.0, -8.0], "shapes": [
            { "shape": "ellipse", "cx": 0.0, "cy": 0.0, "rx": 10.0, "ry": 6.5, "colorSlot": "fur" }
          ]},
          { "name": "tail", "parent": "body", "pivot": [-9.0, -1.0], "shapes": [
            { "shape": "ellipse", "cx": -5.0, "cy": 0.0, "rx": 6.0, "ry": 3.0, "colorSlot": "tail" }
          ]}
        ]
      }],
      "animations": [{
        "id": "custom.beetle.walk",
        "durationSec": 0.24,
        "loopMode": "loop",
        "spriteFrames": [
          { "col": 0, "row": 0, "durationSec": 0.12 },
          { "col": 1, "row": 0, "durationSec": 0.12 }
        ]
      }],
      "entities": [
        {
          "id": "critter.red-panda",
          "category": "groundCritter",
          "names": {"en": "Red Panda", "ru": "Красная панда"},
          "seasons": ["summer"],
          "spawn": {"count": 1, "seasons": ["summer"]},
          "zLayer": 10,
          "locomotion": { "kind": "walker", "walkSpeedDipS": 42.0, "runSpeedDipS": 96.0, "maxJumpGapDip": 32.0 },
          "visual": { "kind": "proceduralRig", "rigId": "custom.red-panda.rig" }
        },
        {
          "id": "insect.pixel-beetle",
          "category": "insect",
          "names": {"en": "Pixel Beetle", "ru": "Пиксельный жук"},
          "seasons": ["summer"],
          "spawn": {"count": 1, "seasons": ["summer"]},
          "zLayer": 15,
          "locomotion": { "kind": "crawler", "crawlSpeedDipS": 28.0 },
          "visual": { "kind": "spriteSheet", "sheetPath": "beetle_strip.png", "frameWPx": 16, "frameHPx": 16, "pivotPx": [8.0, 15.0], "pixelArt": true },
          "animMap": { "move": "custom.beetle.walk", "idle": "custom.beetle.walk" }
        }
      ]
    }"##
}
