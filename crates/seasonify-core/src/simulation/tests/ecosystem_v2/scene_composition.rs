use super::*;

#[test]
fn scene_composition_desktop_total_survives_monitor_hotplug_3_to_1() {
    let mut world = SimulationWorld::new(75);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, _) = ContentRegistry::load_with_dir(&packs_dir);
    world.set_content_registry(std::sync::Arc::new(reg));

    let obs_3 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![
            make_monitor(1, "M1", 0),
            make_monitor(2, "M2", 1920),
            make_monitor(3, "M3", 3840),
        ],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let mut entities = std::collections::BTreeMap::new();
    entities.insert(
        "tale.hedgehog".into(),
        crate::PopulationRule::Desktop { count: 3 },
    );
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.precipitation = crate::PrecipitationMode::Off;
    scene.intensity_pct = 0;
    scene.composition = Some(crate::SceneComposition {
        content: crate::ContentSelection::Mix {
            packs: vec![crate::PackSelection {
                pack_id: "hedgehog-tale".into(),
                default_population: crate::PopulationRule::Off,
                entities,
                ignore_season: true,
            }],
        },
        weather_source: crate::WeatherSource::None,
        style_source: crate::StyleSource::Manual,
        auto_percher_total: 0,
        ambient_cadence: crate::AmbientCadence::Always,
        inactive_frost: crate::InactiveFrostConfig::default(),
        include_builtin_decor: false,
    });
    let prefs = AppPreferences::default();
    let mut frames = Vec::new();
    for t in 1..=5u64 {
        world.step_into(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs_3,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    assert_eq!(world.scene_status(&scene).live_entities, 3);

    let obs_1 = DesktopObservation {
        seq: 2,
        topology_epoch: 2,
        monitors: vec![make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![],
        cursor: None,
    };
    for t in 6..=15u64 {
        world.step_into(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs_1,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    assert_eq!(world.scene_status(&scene).live_entities, 3);
}

#[test]
fn scene_composition_off_precipitation_suppresses_cloud_local_rain() {
    let mut world = SimulationWorld::new(76);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = crate::ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.precipitation = crate::PrecipitationMode::Off;
    scene.intensity_pct = 80;
    scene.layers.storm_cloud = true;
    scene.composition = Some(crate::SceneComposition {
        content: crate::ContentSelection::Mix { packs: Vec::new() },
        weather_source: crate::WeatherSource::BuiltIn,
        style_source: crate::StyleSource::Manual,
        auto_percher_total: 0,
        ambient_cadence: crate::AmbientCadence::Always,
        inactive_frost: crate::InactiveFrostConfig::default(),
        include_builtin_decor: false,
    });
    let prefs = AppPreferences::default();
    let mut frames = Vec::new();
    for t in 1..=300u64 {
        world.step_into(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
        assert_eq!(
            frames[0].particles.len(),
            0,
            "PrecipitationMode::Off in composed mode must emit 0 cloud_local rain particles"
        );
    }
}

fn composed_eurasia_and_owl_scene() -> EditablePreset {
    let mut scene = PresetDefinition::snow_only().spec;
    assert!(!scene.layers.titmouse_at_cursor);
    let mut owl_entities = std::collections::BTreeMap::new();
    owl_entities.insert(
        "owls.snowy-owl".to_string(),
        crate::PopulationRule::Desktop { count: 1 },
    );
    scene.composition = Some(crate::SceneComposition {
        content: crate::ContentSelection::Mix {
            packs: vec![
                crate::PackSelection {
                    pack_id: "builtin-eurasia-winter".to_string(),
                    default_population: crate::PopulationRule::Auto,
                    entities: std::collections::BTreeMap::new(),
                    ignore_season: false,
                },
                crate::PackSelection {
                    pack_id: "community.owls".to_string(),
                    default_population: crate::PopulationRule::Off,
                    entities: owl_entities,
                    ignore_season: true,
                },
            ],
        },
        weather_source: crate::WeatherSource::BuiltIn,
        style_source: crate::StyleSource::Manual,
        auto_percher_total: 4,
        ambient_cadence: crate::AmbientCadence::Always,
        inactive_frost: crate::InactiveFrostConfig::default(),
        include_builtin_decor: false,
    });
    scene
}

#[test]
fn snow_only_composed_with_auto_eurasia_and_manual_owl_spawns_birds_despite_legacy_flag_false() {
    let mut world = SimulationWorld::new(77);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, warnings) = crate::world::ContentRegistry::load_with_dir(&packs_dir);
    assert!(warnings.is_empty(), "{warnings:?}");
    world.set_content_registry(std::sync::Arc::new(reg));

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "DISP-1", 0)],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(200, 200, 1400, 750), true)],
        cursor: None,
    };
    let scene = composed_eurasia_and_owl_scene();
    let prefs = AppPreferences::default();
    let mut frames = Vec::new();
    for t in 1..=180u64 {
        world.step_into(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    let status = world.scene_status(&scene);
    let owl_live = status
        .entities
        .iter()
        .find(|e| e.entity_id == "owls.snowy-owl")
        .map_or(0, |e| e.live_total);
    let eurasia_live: u32 = status
        .entities
        .iter()
        .filter(|e| e.pack_id == "builtin-eurasia-winter")
        .map(|e| e.live_total)
        .sum();
    assert!(
        owl_live >= 1,
        "manual snowy owl must spawn, got {owl_live}, status={:?}",
        status
            .entities
            .iter()
            .filter(|e| e.pack_id == "community.owls" || e.pack_id == "builtin-eurasia-winter")
            .collect::<Vec<_>>()
    );
    assert!(
        eurasia_live >= 1,
        "auto eurasia birds must spawn even with legacy titmouse_at_cursor=false, got {eurasia_live}"
    );
}
