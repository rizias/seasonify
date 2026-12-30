use std::sync::Arc;

use super::{FrameProbe, REGRESSION_SEEDS, mon_1080p_96dpi, step_n, win_rect};
use crate::world::{CategorySelection, ContentRegistry, EntityCategory, PackKind};
use crate::{
    AppPreferences, AtmosphereVisual, ClimateMode, DesktopObservation, EditablePreset,
    MonitorFrame, PrecipitationMode, PresetDefinition, SeasonId, SimulationWorld, WeatherStyle,
};

const WORLD: &str = include_str!("world.pack.json");
const ADDON: &str = r##"{"schemaVersion":3,"packId":"test.addon","kind":"addon",
    "names": {"en": "Test", "ru": "Test"},"version":"1",
    "particles":[{"id":"test.speck","shape":{"kind":"dot"},"colors":["#AABBCC"]}],
    "weather":[{"when":{},"precipitation":[{"particle":"test.speck","ratePerSecPerKpx":32}]}]
}"##;

fn registry(packs: &[&str]) -> Result<Arc<ContentRegistry>, String> {
    let packs = packs
        .iter()
        .map(|raw| ContentRegistry::parse_pack_v3_json(raw))
        .collect::<Result<Vec<_>, _>>()?;
    let mut warnings = Vec::new();
    let registry = ContentRegistry::build_from_packs(packs, None, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    Ok(Arc::new(registry))
}

fn desktop() -> DesktopObservation {
    DesktopObservation {
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: vec![win_rect(1, 200, 190, 900, 600, true)],
        topology_epoch: 1,
        ..Default::default()
    }
}

fn select(id: &str) -> AppPreferences {
    AppPreferences {
        exclusive_world_pack_id: Some(id.into()),
        ..Default::default()
    }
}

fn winter() -> EditablePreset {
    let mut scene = PresetDefinition::new_year().spec;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Winter,
    };
    scene.intensity_pct = 100;
    scene.layers.corner_frost = true;
    scene
}

fn assert_exclusive(world: &SimulationWorld, frame: &MonitorFrame, prefix: &str) {
    let probe = FrameProbe::new(frame);
    let entity = format!("{prefix}.marker");
    let particle = format!("{prefix}.ash");
    let cover = format!("{prefix}.ash-layer");
    let decor = world
        .content_registry()
        .decor_id_for(&format!("{prefix}.strand"));
    assert_eq!(probe.entity_count(&entity), 1);
    assert_eq!(probe.total_entity_count(), 1);
    assert_eq!(world.world_arena().live_entity_count(), 1);
    assert!(probe.particle_count(&particle) > 0);
    assert_eq!(probe.total_particles(), probe.particle_count(&particle));
    assert!(frame.cover.iter().all(|c| c.medium_id == cover));
    assert_eq!(frame.decor.len(), 2);
    assert!(frame.decor.iter().all(|d| Some(d.decor_id) == decor));
    assert!(matches!(
        frame.atmosphere.as_slice(),
        [AtmosphereVisual::Fog { .. }, AtmosphereVisual::Tint { .. }]
    ));
}

fn assert_winter(frame: &MonitorFrame) {
    let probe = FrameProbe::new(frame);
    assert!(probe.bird_count() > 0);
    assert!(probe.particle_count("snow") > 0);
    assert!(probe.icicle_count() > 0);
    assert!(probe.taskbar_cover_max_height("snow") > 0.0);
    assert!(probe.corner_frost_total() > 0.0);
    assert!(probe.entities_with_prefix("dust.").is_empty());
    assert_eq!(probe.particle_count("dust.ash"), 0);
    assert!(!frame.cover.iter().any(|c| c.medium_id == "dust.ash-layer"));
    assert!(!frame.atmosphere.iter().any(|v| matches!(
        v,
        AtmosphereVisual::Fog { .. } | AtmosphereVisual::Tint { .. }
    )));
}

#[test]
fn exclusive_world_replaces_live_winter_and_releases_all_handles() -> Result<(), String> {
    let registry = registry(&[WORLD])?;
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        world.set_content_registry(Arc::clone(&registry));
        world.world_arena_mut().set_entity_capacity(128);
        let obs = desktop();
        let mut scene = winter();
        let normal = AppPreferences::default();
        let winter_frame = step_n(&mut world, 180, &obs, &normal, &scene);
        assert_winter(&winter_frame[0]);
        let roster = world
            .content_registry()
            .resolve_active_birds("RU", SeasonId::Winter, &[]);
        scene.enabled_creatures.clone_from(&roster);
        scene.pinned_out_of_season.clone_from(&roster);
        scene.category_selections.insert(
            EntityCategory::Bird,
            CategorySelection::Only { ids: roster },
        );
        let prefs = select("dust.world");
        let first = step_n(&mut world, 1, &obs, &prefs, &scene);
        assert_exclusive(&world, &first[0], "dust");
        assert_eq!(world.world_arena().entity_capacity(), 128);
        assert!(
            winter_frame[0].entities.iter().all(|e| world
                .world_arena()
                .entities()
                .get(e.id)
                .is_none())
        );
        let frames = step_n(&mut world, 180, &obs, &prefs, &scene);
        assert_exclusive(&world, &frames[0], "dust");
        assert!(FrameProbe::new(&frames[0]).taskbar_cover_max_height("dust.ash-layer") > 0.0);
        let id = frames[0].entities[0].id;
        let back = step_n(&mut world, 1, &obs, &normal, &scene);
        assert!(world.world_arena().entities().get(id).is_none());
        assert_eq!(FrameProbe::new(&back[0]).particle_count("dust.ash"), 0);
        assert!(
            back[0]
                .decor
                .iter()
                .all(|d| Some(d.decor_id) != registry.decor_id_for("dust.strand"))
        );
        assert_winter(&step_n(&mut world, 180, &obs, &normal, &scene)[0]);
    }
    Ok(())
}

#[test]
fn switching_worlds_and_reloading_resolve_ownership_by_pack_id() -> Result<(), String> {
    let other = WORLD.replace("dust.", "mist.");
    let mut world = SimulationWorld::new(1);
    world.set_content_registry(registry(&[WORLD, &other])?);
    let obs = desktop();
    let scene = winter();
    let prefs = select("mist.world");
    step_n(&mut world, 120, &obs, &select("dust.world"), &scene);
    let switched = step_n(&mut world, 1, &obs, &prefs, &scene);
    assert_exclusive(&world, &switched[0], "mist");
    let old = world.content_registry().resolve_world_pack("mist.world");
    let updated = other
        .replace("mist.", "fresh.")
        .replace("fresh.world", "mist.world");
    world.set_content_registry(registry(&[&updated, WORLD])?);
    assert_ne!(
        old,
        world.content_registry().resolve_world_pack("mist.world")
    );
    assert_eq!(world.exclusive_world_pack_id(), Some("mist.world"));
    let frame = step_n(&mut world, 1, &obs, &prefs, &scene);
    assert_exclusive(&world, &frame[0], "fresh");
    let changed = ADDON.replace("test.addon", "mist.world");
    let mut removed = world.clone();
    removed.set_content_registry(registry(&[WORLD])?);
    assert_eq!(removed.exclusive_world_pack_id(), None);
    assert_eq!(removed.world_arena().live_entity_count(), 0);
    assert_winter(&step_n(&mut removed, 180, &obs, &prefs, &scene)[0]);

    let mut kind_changed = world.clone();
    kind_changed.set_content_registry(registry(&[WORLD, &changed])?);
    assert_eq!(kind_changed.exclusive_world_pack_id(), Some("mist.world"));
    let switched_to_addon = step_n(&mut kind_changed, 180, &obs, &prefs, &scene);
    let probe = FrameProbe::new(&switched_to_addon[0]);
    assert!(probe.particle_count("test.speck") > 0);
    assert_eq!(probe.particle_count("snow"), 0);
    assert_eq!(probe.total_entity_count(), 0);
    Ok(())
}

#[test]
fn addon_and_missing_ids_fall_back_to_normal_winter() -> Result<(), String> {
    let registry = registry(&[ADDON, WORLD])?;
    assert!(registry.is_world_pack("dust.world"));
    assert!(!registry.is_world_pack("test.addon"));
    assert!(registry.is_exclusive_pack_selectable("test.addon"));
    assert!(!registry.is_exclusive_pack_selectable("test.unknown"));
    let worlds: Vec<_> = registry.world_packs().filter(|p| !p.built_in).collect();
    assert_eq!(worlds.len(), 1);
    assert_eq!(worlds[0].kind, PackKind::World);
    assert_eq!(worlds[0].pack_id, "dust.world");

    let mut solo_addon = SimulationWorld::new(42);
    solo_addon.set_content_registry(Arc::clone(&registry));
    let exclusive = step_n(
        &mut solo_addon,
        30,
        &desktop(),
        &select("dust.world"),
        &winter(),
    );
    assert_exclusive(&solo_addon, &exclusive[0], "dust");
    let addon_frames = step_n(
        &mut solo_addon,
        180,
        &desktop(),
        &select("test.addon"),
        &winter(),
    );
    assert_eq!(solo_addon.exclusive_world_pack_id(), Some("test.addon"));
    let addon_probe = FrameProbe::new(&addon_frames[0]);
    assert!(addon_probe.particle_count("test.speck") > 0);
    assert_eq!(addon_probe.particle_count("snow"), 0);
    assert_eq!(addon_probe.total_entity_count(), 0);

    let mut unknown = SimulationWorld::new(42);
    unknown.set_content_registry(Arc::clone(&registry));
    let exclusive = step_n(
        &mut unknown,
        30,
        &desktop(),
        &select("dust.world"),
        &winter(),
    );
    assert_exclusive(&unknown, &exclusive[0], "dust");
    let frames = step_n(
        &mut unknown,
        180,
        &desktop(),
        &select("test.unknown"),
        &winter(),
    );
    assert_eq!(unknown.exclusive_world_pack_id(), None);
    assert_winter(&frames[0]);
    assert!(FrameProbe::new(&frames[0]).particle_count("test.speck") > 0);
    Ok(())
}

#[test]
fn exclusive_wildcard_weather_respects_intensity_and_dry_modes() -> Result<(), String> {
    let obs = desktop();
    let prefs = select("dust.world");
    for source in ["precipitation", "constant", "wind"] {
        let mut pack: serde_json::Value = serde_json::from_str(WORLD).map_err(|e| e.to_string())?;
        pack["weather"][0]["precipitation"][0]["intensityFrom"] = source.into();
        let reg = registry(&[&pack.to_string()])?;
        let count = |intensity, precipitation, style| {
            let mut scene = winter();
            scene.climate_mode = ClimateMode::Fixed {
                season: SeasonId::Summer,
            };
            scene.weather_style = style;
            scene.layers.blizzard_wind = true;
            scene.intensity_pct = intensity;
            scene.precipitation = precipitation;
            let mut world = SimulationWorld::new(42);
            world.set_content_registry(Arc::clone(&reg));
            let frames = step_n(&mut world, 1, &obs, &prefs, &scene);
            let frame = &frames[0];
            if intensity == 0 || precipitation == PrecipitationMode::Off {
                assert!(matches!(
                    frame.atmosphere.as_slice(),
                    [AtmosphereVisual::Tint { .. }]
                ));
                assert!(frame.particles.is_empty());
            } else {
                assert_exclusive(&world, frame, "dust");
            }
            FrameProbe::new(frame).particle_count("dust.ash")
        };
        assert_eq!(count(0, PrecipitationMode::Auto, WeatherStyle::Blizzard), 0);
        assert_eq!(
            count(100, PrecipitationMode::Off, WeatherStyle::Blizzard),
            0
        );
        let low = count(25, PrecipitationMode::Auto, WeatherStyle::Blizzard);
        let high = count(100, PrecipitationMode::Auto, WeatherStyle::Blizzard);
        let calm = count(100, PrecipitationMode::Auto, WeatherStyle::Calm);
        if source == "wind" {
            assert!(high > calm * 5);
        } else {
            assert!(calm.abs_diff(high) < high / 4);
        }
        if source == "precipitation" {
            assert!(high > low * 3);
        } else {
            assert_eq!(high, low);
        }
    }
    Ok(())
}

#[test]
fn inactive_weather_cannot_trigger_or_suppress_an_active_world_layer() -> Result<(), String> {
    let mut pack = ContentRegistry::parse_pack_v3_json(WORLD)?;
    let mut addon = ContentRegistry::parse_pack_v3_json(ADDON)?;
    let mut borrowed = pack.weather[0].clone();
    borrowed.gate = None;
    addon.weather.push(borrowed);
    addon.weather[0].when.seasons.push(SeasonId::Summer);
    addon.weather[0].atmosphere.push("dust.tint".into());
    pack.weather[0].when.seasons.push(SeasonId::Summer);
    let mut warnings = Vec::new();
    let reg = ContentRegistry::build_from_packs(vec![pack, addon], None, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut world = SimulationWorld::new(1);
    world.set_content_registry(Arc::new(reg));
    let frames = step_n(&mut world, 60, &desktop(), &select("dust.world"), &winter());
    assert!(frames[0].particles.is_empty());
    assert!(matches!(
        frames[0].atmosphere.as_slice(),
        [AtmosphereVisual::Tint { .. }]
    ));
    Ok(())
}

#[test]
fn a_world_cannot_overwrite_another_scopes_definition() -> Result<(), String> {
    let addon = ContentRegistry::parse_pack_v3_json(ADDON)?;
    let mut world = ContentRegistry::parse_pack_v3_json(WORLD)?;
    world.particles.push(addon.particles[0].clone());
    let mut collision = world.clone();
    let builtins = ContentRegistry::with_built_ins();
    let snow = builtins
        .weather_mappings()
        .iter()
        .find(|m| m.when.modes.contains(&PrecipitationMode::Snow))
        .and_then(|m| m.precipitation.first())
        .and_then(|entry| builtins.particle_def(&entry.particle))
        .ok_or("missing snow")?;
    collision.particles.push(snow.clone());
    for (packs, id) in [
        (vec![collision], snow.id.as_str()),
        (vec![addon.clone(), world.clone()], "test.speck"),
        (vec![world, addon.clone()], "test.speck"),
        (vec![addon.clone(), addon], "test.addon"),
    ] {
        let mut warnings = Vec::new();
        let registry = ContentRegistry::build_from_packs(packs, None, &mut warnings);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains(id), "{warnings:?}");
        let mut sim = SimulationWorld::new(1);
        sim.set_content_registry(Arc::new(registry));
        let frames = step_n(
            &mut sim,
            1,
            &desktop(),
            &AppPreferences::default(),
            &winter(),
        );
        assert!(FrameProbe::new(&frames[0]).particle_count("snow") > 0);
    }
    Ok(())
}

#[test]
fn default_preference_json_is_unchanged_and_world_id_round_trips() -> Result<(), serde_json::Error>
{
    let default = serde_json::to_value(AppPreferences::default())?;
    assert!(default.get("exclusiveWorldPackId").is_none());
    assert_eq!(
        serde_json::from_value::<AppPreferences>(default)?,
        AppPreferences::default()
    );
    let prefs = select("dust.world");
    let json = serde_json::to_value(&prefs)?;
    assert_eq!(json["exclusiveWorldPackId"], "dust.world");
    assert_eq!(serde_json::from_value::<AppPreferences>(json)?, prefs);
    Ok(())
}

#[test]
fn preview_file_selects_world_in_the_sandbox() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("seasonify-world-preview-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("world.pack.json");
    std::fs::write(&path, WORLD)?;
    let preview = ContentRegistry::load_preview_file(&path);
    std::fs::remove_file(path)?;
    std::fs::remove_dir(dir)?;
    let mut world = SimulationWorld::new(1);
    world.set_content_registry(Arc::new(preview?.0));
    let frames = step_n(
        &mut world,
        1,
        &desktop(),
        &AppPreferences::default(),
        &winter(),
    );
    assert_exclusive(&world, &frames[0], "dust");
    Ok(())
}
