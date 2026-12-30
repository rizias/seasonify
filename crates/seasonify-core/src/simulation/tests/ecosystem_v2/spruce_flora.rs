use super::*;

#[test]
fn spruce_uses_a_distinct_visible_ledge_on_each_monitor() {
    let mut world = SimulationWorld::new(1);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "left", 0), make_monitor(2, "right", 1920)],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(1400, 230, 2400, 610), true),
            make_win(2, DesktopRectPx::new(2600, 330, 3300, 720), false),
        ],
        cursor: None,
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.holiday_policy = crate::HolidayPolicy::AlwaysOn;
    scene.layers.spruce_tree = true;
    let frames = step_once(&mut world, 1, &obs, &AppPreferences::default(), &scene);
    let positions: Vec<_> = frames
        .iter()
        .flat_map(|frame| &frame.entities)
        .filter(|entity| entity.entity_id.as_ref() == "flora.spruce-tree")
        .map(|entity| entity.pos.y)
        .collect();
    assert_eq!(positions, [230.0, 330.0]);
}

#[test]
fn seasonal_tree_moves_from_empty_desktop_ground_to_an_eligible_window() {
    let mut world = SimulationWorld::new(1);
    let mon = make_monitor(1, "desktop", 0);
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = crate::ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    scene.layers.flora_growth = true;
    let prefs = AppPreferences::default();
    let mut tree_y = |tick, obs: &DesktopObservation| {
        step_once(&mut world, tick, obs, &prefs, &scene)[0]
            .entities
            .iter()
            .find(|e| e.entity_id.as_ref() == "flora.seasonal-tree")
            .map(|e| e.pos.y)
    };
    assert_eq!(tree_y(1, &obs), Some(1040.0));
    obs.windows_front_to_back
        .push(make_win(1, DesktopRectPx::new(150, 210, 900, 600), true));
    assert_eq!(tree_y(2, &obs), Some(210.0));
}

#[test]
fn scene_composition_snow_only_spawns_particles_with_zero_entities() {
    let mut world = SimulationWorld::new(71);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0), make_monitor(2, "M2", 1920)],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.precipitation = crate::PrecipitationMode::Snow;
    scene.intensity_pct = 60;
    scene.bird_count = 6;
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
    for t in 1..=30u64 {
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
    let particles: usize = frames.iter().map(|f| f.particles.len()).sum();
    let entities: usize = frames.iter().map(|f| f.entities.len()).sum();
    assert!(particles > 0, "snow-only scene must emit snow particles");
    assert_eq!(
        entities, 0,
        "snow-only scene must spawn 0 entities when Mix.packs is empty"
    );
}

#[test]
fn scene_composition_snow_plus_hedgehog_tale_one_each_across_3_monitors_equals_five() {
    let mut world = SimulationWorld::new(72);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, warnings) = ContentRegistry::load_with_dir(&packs_dir);
    assert!(warnings.is_empty(), "pack load warnings: {warnings:?}");
    world.set_content_registry(std::sync::Arc::new(reg));

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![
            make_monitor(1, "M1", 0),
            make_monitor(2, "M2", 1920),
            make_monitor(3, "M3", 3840),
        ],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(200, 200, 1600, 800), true)],
        cursor: None,
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.precipitation = crate::PrecipitationMode::Snow;
    scene.intensity_pct = 60;
    scene.composition = Some(crate::SceneComposition {
        content: crate::ContentSelection::Mix {
            packs: vec![crate::PackSelection {
                pack_id: "hedgehog-tale".into(),
                default_population: crate::PopulationRule::Desktop { count: 1 },
                entities: std::collections::BTreeMap::new(),
                ignore_season: true,
            }],
        },
        weather_source: crate::WeatherSource::BuiltIn,
        style_source: crate::StyleSource::Manual,
        auto_percher_total: 0,
        ambient_cadence: crate::AmbientCadence::Always,
        inactive_frost: crate::InactiveFrostConfig::default(),
        include_builtin_decor: false,
    });
    let prefs = AppPreferences::default();
    let mut frames = Vec::new();
    for t in 1..=20u64 {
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
    let particles: usize = frames.iter().map(|f| f.particles.len()).sum();
    assert!(particles > 0, "composed snow + pack must still snow");
    let status = world.scene_status(&scene);
    assert_eq!(
        status.live_entities, 5,
        "expected exact 5 desktop-total tale creatures across 3 monitors, got {:?}",
        status.entities
    );
    assert!(
        status.entities.iter().all(|e| e.pack_id == "hedgehog-tale"),
        "built-in entities must remain inactive: {:?}",
        status.entities
    );
}

#[test]
fn scene_composition_allows_50_explicit_instances_bypassing_max_per_monitor() {
    let mut world = SimulationWorld::new(73);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, _) = ContentRegistry::load_with_dir(&packs_dir);
    world.set_content_registry(std::sync::Arc::new(reg));

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let mut entities = std::collections::BTreeMap::new();
    entities.insert(
        "tale.white-horse".into(),
        crate::PopulationRule::Desktop { count: 50 },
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
    for t in 1..=10u64 {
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
    assert_eq!(status.live_entities, 50);
    let horse = status
        .entities
        .iter()
        .find(|e| e.entity_id == "tale.white-horse")
        .expect("horse status");
    assert_eq!(horse.live_total, 50);
    assert_eq!(horse.effective_target, 50);
}

#[test]
fn scene_composition_explicit_percher_works_when_auto_percher_total_is_zero() {
    let mut world = SimulationWorld::new(74);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, _) = ContentRegistry::load_with_dir(&packs_dir);
    world.set_content_registry(std::sync::Arc::new(reg));

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0), make_monitor(2, "M2", 1920)],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(200, 200, 1400, 750), true)],
        cursor: None,
    };
    let mut entities = std::collections::BTreeMap::new();
    entities.insert(
        "owls.snowy-owl".into(),
        crate::PopulationRule::Desktop { count: 1 },
    );
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.bird_count = 0;
    scene.precipitation = crate::PrecipitationMode::Off;
    scene.intensity_pct = 0;
    scene.composition = Some(crate::SceneComposition {
        content: crate::ContentSelection::Mix {
            packs: vec![crate::PackSelection {
                pack_id: "community.owls".into(),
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
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    let status = world.scene_status(&scene);
    assert_eq!(status.live_entities, 1);
    let owl = status
        .entities
        .iter()
        .find(|e| e.entity_id == "owls.snowy-owl")
        .expect("snowy owl");
    assert_eq!(owl.live_total, 1);
}
