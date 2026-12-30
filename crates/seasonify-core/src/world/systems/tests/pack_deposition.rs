use super::*;

#[test]
fn pack_deposition_and_shedding_use_medium_ids_even_with_matching_styles()
-> Result<(), &'static str> {
    let reg = load_temp_v3_pack("cover_deposit", COVER_PACK);
    let id = reg.medium_id_for("author.dune").ok_or("missing medium")?;
    let mut world = SimulationWorld::new(836);
    world.set_content_registry(reg);
    let prefs = exclusive_prefs("author.cover");
    let mut scene = make_isolated_summer_scene();
    scene.precipitation = PrecipitationMode::Auto;
    scene.intensity_pct = 100;
    scene.theme = crate::RenderThemeId::NeutralFluent;
    scene.layers.flora_growth = true;
    scene.layers.slab_sliding = true;
    scene.layers.cursor_snow_brush = true;
    let win = make_window(2, DesktopRectPx::new(-590, 140, -180, 300));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, -640, 640, 360)],
        windows_front_to_back: vec![win.clone()],
        cursor: None,
    };
    for i in 1..=15 {
        step_world(&mut world, i, 0.05, &obs, &prefs, &scene);
    }
    let cursor = |x| {
        Some(crate::geometry::CursorSample {
            pos: crate::geometry::DesktopPointPx { x, y: 138 },
            observed_ms: 500,
        })
    };
    obs.cursor = cursor(-550);
    let before = step_world(&mut world, 16, 0.05, &obs, &prefs, &scene);
    let strip = before[0]
        .cover
        .iter()
        .find(|c| c.medium_id == "author.dune" && c.origin_x == 50.0)
        .ok_or("missing window deposit")?;
    assert_eq!(strip.primary_rgba, [160, 176, 192, 208]);
    assert_eq!(strip.highlight_rgba, [68, 85, 102, 255]);
    assert!(strip.heights.iter().all(|h| *h <= 5.0));
    let depth = world.world_arena().cover().depth_dip(
        &obs.monitors[0],
        crate::world::SurfaceRef::WindowTop(win.id),
        id,
        [0., 410.],
    );
    assert!(depth > 1.0);
    obs.cursor = cursor(-250);
    let brushed = step_world(&mut world, 17, 0.05, &obs, &prefs, &scene);
    assert!(
        brushed[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "author.puff")
    );
    assert!(
        brushed[0]
            .cover
            .iter()
            .any(|c| c.medium_id == "author.moss" && c.heights[0] > 1.6)
    );
    obs.windows_front_to_back.clear();
    let shed = step_world(&mut world, 18, 0.05, &obs, &prefs, &scene);
    assert!(
        shed[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "author.clump")
    );
    assert!(
        shed[0]
            .cover
            .iter()
            .all(|c| !matches!(c.surface, crate::geometry::SurfaceKey::Window { .. }))
    );
    Ok(())
}

#[test]
fn external_cover_sprite_paints_visible_columns_once() -> Result<(), Box<dyn std::error::Error>> {
    use crate::{ScenePainter, SoftwareSurface, WinterScenePainter, encode_png_rgba};

    let dir = std::env::temp_dir().join(format!("seasonify-tex-cover-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("cover.pack.json");
    let sheet = dir.join("cover.png");
    let pack = COVER_PACK.replace(
        r#""id":"author.dune""#,
        r#""id":"author.dune","sprite":"cover.png""#,
    );
    std::fs::write(&path, pack)?;
    std::fs::write(&sheet, encode_png_rgba(1, 1, &[255, 0, 0, 128]))?;
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_file(path)?;
    std::fs::remove_file(sheet)?;
    std::fs::remove_dir(dir)?;
    assert!(warnings.is_empty(), "{warnings:?}");

    let id = reg.medium_id_for("author.dune").ok_or("missing dune")?;
    let mut world = SimulationWorld::new(838);
    world.set_content_registry(Arc::new(reg));
    let prefs = exclusive_prefs("author.cover");
    let mut scene = make_isolated_summer_scene();
    scene.layers.slab_sliding = false;
    scene.layers.window_accumulation = true;
    let win = make_window(2, DesktopRectPx::new(-590, 140, -390, 300));
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, -640, 640, 360)],
        windows_front_to_back: vec![win.clone()],
        cursor: None,
    };
    step_world(&mut world, 0, FixedTick::HZ_60, &obs, &prefs, &scene);
    world.world_arena_mut().cover.seed(
        (
            obs.monitors[0].id,
            crate::SurfaceKey::Window { id: win.id },
            id,
        ),
        crate::WorldPointPx {
            x: -590.0,
            y: 140.0,
        },
        200.0,
        4.0,
    );
    let mut frames = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let frame = &mut frames[0];
    let strip = frame
        .cover
        .iter_mut()
        .find(|c| c.medium_id == "author.dune")
        .ok_or("missing cover")?;
    strip.heights[1] = 0.0;
    frame.atmosphere.clear();
    let mut surface = SoftwareSurface::new(640, 360);
    WinterScenePainter::new().draw(frame, &mut surface)?;
    assert_eq!(surface.pixel_bgra(52, 138), Some([0, 0, 128, 128]));
    assert_eq!(surface.pixel_bgra(56, 138), Some([0; 4]));
    assert_eq!(surface.pixel_bgra(60, 138), Some([0, 0, 128, 128]));
    assert_eq!(surface.pixel_bgra(60, 140), Some([0; 4]));
    Ok(())
}

fn shed_pack(both: bool) -> Result<String, serde_json::Error> {
    let mut pack: serde_json::Value = serde_json::from_str(COVER_PACK)?;
    let pieces: serde_json::Value = serde_json::from_str(super::built_in_cover::DECOR_PACK)?;
    pack["rigs"] = pieces["rigs"].clone();
    pack["entities"] = pieces["entities"].clone();
    let drag = &mut pack["surfaceMedia"][0]["onWindowDrag"];
    drag["shedAsEntity"] = "author.piece".into();
    if !both {
        drag["shedAsParticle"] = serde_json::Value::Null;
    }
    serde_json::to_string(&pack)
}

#[test]
fn cover_rejects_non_ballistic_shed_entities() -> Result<(), serde_json::Error> {
    let pack = shed_pack(false)?.replace("ballistic", "staticAnchored");
    assert!(
        ContentRegistry::parse_pack_v3_json(&pack)
            .is_err_and(|e| e.contains("onWindowDrag.shedAsEntity"))
    );
    Ok(())
}

#[test]
fn drag_and_minimize_shed_ballistic_entities_with_optional_particles()
-> Result<(), Box<dyn std::error::Error>> {
    let prefs = exclusive_prefs("author.cover");
    let mut scene = make_isolated_summer_scene();
    scene.layers.slab_sliding = true;
    scene.layers.window_accumulation = true;
    scene
        .category_selections
        .insert(EntityCategory::Prop, CategorySelection::Auto);
    for both in [false, true] {
        let reg = load_temp_v3_pack("shed_piece", &shed_pack(both)?);
        let medium = reg.medium_id_for("author.dune").ok_or("missing dune")?;
        let piece = reg.def_id_for("author.piece").ok_or("missing piece")?;
        for minimize in [false, true] {
            let mut world = SimulationWorld::new(837);
            world.set_content_registry(Arc::clone(&reg));
            let mut obs = DesktopObservation {
                seq: 1,
                topology_epoch: 1,
                monitors: vec![percher_motion(1, -640, 640, 360)],
                windows_front_to_back: vec![make_window(
                    2,
                    DesktopRectPx::new(-590, 140, -390, 300),
                )],
                cursor: None,
            };
            step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
            assert!(
                !world
                    .world_arena()
                    .entities()
                    .iter()
                    .any(|(_, e)| e.def == piece)
            );
            let win = &mut obs.windows_front_to_back[0];
            world.world_arena_mut().cover.seed(
                (
                    obs.monitors[0].id,
                    crate::SurfaceKey::Window { id: win.id },
                    medium,
                ),
                crate::WorldPointPx {
                    x: -590.0,
                    y: 140.0,
                },
                200.0,
                2.0,
            );
            if minimize {
                win.is_minimized = true;
            } else {
                win.geometry.visible_frame = DesktopRectPx::new(-550, 140, -350, 300);
            }
            obs.seq += 1;
            let frames = step_world(&mut world, 2, FixedTick::HZ_60, &obs, &prefs, &scene);
            assert_eq!(
                frames[0]
                    .particles
                    .iter()
                    .any(|p| p.appearance.id == "author.clump"),
                both
            );
            let (_, shed) = world
                .world_arena()
                .entities()
                .iter()
                .find(|(_, e)| e.def == piece)
                .ok_or("missing shed entity")?;
            assert_eq!(shed.monitor, obs.monitors[0].id);
            assert!(matches!(shed.anchor, Anchor::Free));
            assert!(matches!(
                shed.loco,
                crate::world::LocomotionState::Ballistic { resting: false, .. }
            ));
            assert!((50.0..250.0).contains(&shed.kin.pos[0]));
            assert!(shed.kin.vel[1] > 0.0);
            if !minimize {
                assert!(shed.kin.pos[0] < 90.0 && shed.kin.vel[0] < 0.0);
            }
        }
    }
    Ok(())
}

pub(super) fn count_frame_entity(frame: &MonitorFrame, entity_id: &str) -> usize {
    frame
        .entities
        .iter()
        .filter(|e| e.entity_id.as_ref() == entity_id)
        .count()
}

pub(super) fn flock_desktop() -> DesktopObservation {
    DesktopObservation {
        monitors: vec![percher_motion(1, 0, 1200, 720)],
        windows_front_to_back: vec![make_window(1, DesktopRectPx::new(100, 180, 1100, 600))],
        ..Default::default()
    }
}

#[test]
fn flock_rechecks_night_only_definitions_without_changing_the_winter_roster() {
    let mut world = SimulationWorld::new(2401);
    let mut scene = make_isolated_summer_scene();
    scene.bird_count = 12;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Winter,
    };
    scene
        .category_selections
        .insert(EntityCategory::Bird, CategorySelection::Auto);
    let obs = flock_desktop();
    let prefs = AppPreferences::default();
    for (tick, night) in [(1, false), (2, true), (3, false)] {
        scene.solar_rhythm = if night {
            SolarRhythmMode::AlwaysEvening
        } else {
            SolarRhythmMode::AlwaysDay
        };
        let frames = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        assert_eq!(
            frames[0]
                .entities
                .iter()
                .filter(|e| e.category == EntityCategory::Bird)
                .count(),
            12
        );
        assert_eq!(
            count_frame_entity(&frames[0], "forest.pygmy-owl") > 0,
            night
        );
    }
}

#[test]
fn external_flock_enforces_its_own_toggle_weather_and_nested_spawn_predicate() {
    use crate::config::WeatherStyle;
    let registry = load_temp_v3_pack(
        "flock_gates",
        r#"{
      "schemaVersion":3, "packId":"custom.flock", "version":"1",
      "names": {"en": "Flock", "ru": "Flock"},
      "toggles":[{"id":"custom.show","names": {"en": "Show", "ru": "Show"},
                  "default":false,"legacyLayerField":"spruceTree"}],
      "entities":[{
        "id":"custom.guest", "category":"bird", "names": {"en": "Guest", "ru": "Guest"},
        "gate":"custom.show", "tags":["flocking","bird"], "seasons":["summer"],
        "spawn":{"weather":["calm"],"when":{"kind":"all","items":[
          {"kind":"cursorWithin","radiusDip":40},
          {"kind":"not","inner":{"kind":"any","items":[
          {"kind":"timeOfDay","phase":"night"},{"kind":"chance","perSec":0}
        ]}}]}},
        "locomotion":{"kind":"percher","hopSpeedDipS":100,"flightSpeedDipS":220},
        "visual":{"kind":"proceduralRig","rigId":"global.barn-swallow"}
      }]
    }"#,
    );
    let mut world = SimulationWorld::new(2402);
    world.set_content_registry(registry);
    let mut scene = make_isolated_summer_scene();
    scene.bird_count = 6;
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec!["custom.guest".into()],
        },
    );
    let mut obs = flock_desktop();
    let prefs = AppPreferences::default();
    for (tick, gate, weather, solar, expected) in [
        (1, true, WeatherStyle::Calm, SolarRhythmMode::AlwaysDay, 0),
        (2, true, WeatherStyle::Calm, SolarRhythmMode::AlwaysDay, 6),
        (3, true, WeatherStyle::Thaw, SolarRhythmMode::AlwaysDay, 0),
        (
            4,
            true,
            WeatherStyle::Calm,
            SolarRhythmMode::AlwaysEvening,
            0,
        ),
        (5, true, WeatherStyle::Calm, SolarRhythmMode::AlwaysDay, 6),
        (6, false, WeatherStyle::Calm, SolarRhythmMode::AlwaysDay, 0),
    ] {
        scene.layers.spruce_tree = gate;
        scene.weather_style = weather;
        scene.solar_rhythm = solar;
        obs.cursor = (tick > 1).then_some(crate::geometry::CursorSample {
            pos: crate::geometry::DesktopPointPx { x: 600, y: 680 },
            observed_ms: tick * 16,
        });
        let frames = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        assert_eq!(count_frame_entity(&frames[0], "custom.guest"), expected);
    }
    scene.layers.spruce_tree = true;
    obs.monitors.push(percher_motion(2, 1200, 1200, 720));
    obs.cursor = Some(crate::geometry::CursorSample {
        pos: crate::geometry::DesktopPointPx { x: 1800, y: 680 },
        observed_ms: 112,
    });
    let frames = step_world(&mut world, 7, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(count_frame_entity(&frames[0], "custom.guest"), 0);
    assert_eq!(count_frame_entity(&frames[1], "custom.guest"), 6);
}
