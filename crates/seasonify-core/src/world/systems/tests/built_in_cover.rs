use super::*;

#[test]
fn built_in_cover_keeps_layer_order_and_theme_pixels() -> Result<(), &'static str> {
    use crate::{RenderThemeId, ScenePainter, SoftwareSurface, WinterScenePainter};
    let mon = percher_motion(1, 0, 640, 360);
    let win = make_window(2, DesktopRectPx::new(60, 140, 500, 280));
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win.clone()],
        cursor: None,
    };
    let mut scene = make_isolated_summer_scene();
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Autumn,
    };
    scene.layers.flora_growth = true;
    scene.layers.corner_frost = false;
    let prefs = AppPreferences::default();
    for (theme, pixel) in [
        (RenderThemeId::CompactCozy, [253, 248, 242, 253]),
        (RenderThemeId::NeutralFluent, [238, 225, 212, 238]),
        (RenderThemeId::PixelArt, [254, 249, 238, 255]),
    ] {
        scene.theme = theme;
        let mut world = SimulationWorld::new(987);
        world.seed_drift_for_test(
            mon.id,
            crate::geometry::SurfaceKey::Window { id: win.id },
            60.0,
            140.0,
            440.0,
            8.0,
        );
        let frames = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
        let frame = &frames[0];
        let ids: Vec<_> = frame
            .cover
            .iter()
            .map(|strip| strip.medium_id.as_str())
            .collect();
        assert_eq!(ids, ["builtin.grass", "builtin.leaves", "builtin.snow"]);
        assert_eq!(frame.cover[0].base_rgba, [74, 58, 42, 220]);
        assert_eq!(frame.cover[1].primary_rgba, [216, 118, 42, 245]);
        let mut surface = SoftwareSurface::new(640, 360);
        WinterScenePainter::new()
            .draw(frame, &mut surface)
            .map_err(|_| "paint failed")?;
        assert_eq!(surface.pixel_bgra(240, 137), Some(pixel), "{theme:?}");
        assert_eq!(surface.pixel_bgra(240, 141), Some([0; 4]));
    }
    Ok(())
}

#[test]
fn strand_tracks_wind_cursor_theme_and_night_light() {
    use crate::RenderThemeId;
    use crate::config::WeatherStyle;
    use crate::geometry::{CursorSample, DesktopPointPx};
    let mut scene = PresetDefinition::new_year().spec;
    scene.bird_count = 0;
    scene.intensity_pct = 0;
    scene.layers.icicles_and_shards = false;
    scene.theme = RenderThemeId::CompactCozy;
    scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
    let prefs = AppPreferences::default();
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 640, 360)],
        windows_front_to_back: vec![make_window(9, DesktopRectPx::new(50, 100, 530, 300))],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 100, y: 109 },
            observed_ms: 0,
        }),
    };
    let mut world = SimulationWorld::new(42);
    let day = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let wire = &day[0].decor[0];
    assert_eq!(wire.points.len(), 21);
    assert!(wire.points[2].y > wire.points[1].y && wire.points[1].y > wire.points[0].y);
    assert_eq!(wire.ornaments[0].color_rgba, [255, 96, 92, 255]);
    let calm = step_world(
        &mut world.clone(),
        2,
        FixedTick::HZ_60,
        &obs,
        &prefs,
        &scene,
    );
    scene.weather_style = WeatherStyle::Blizzard;
    scene.layers.blizzard_wind = true;
    let windy = step_world(
        &mut world.clone(),
        2,
        FixedTick::HZ_60,
        &obs,
        &prefs,
        &scene,
    );
    assert!(windy[0].decor[0].sway_x_px > calm[0].decor[0].sway_x_px);
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: 160, y: 109 },
        observed_ms: 16,
    });
    scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    scene.theme = RenderThemeId::NeutralFluent;
    let brushed = step_world(&mut world, 2, FixedTick::HZ_60, &obs, &prefs, &scene);
    let shifted = &brushed[0].decor[0];
    assert!(shifted.sway_x_px > windy[0].decor[0].sway_x_px + 1.0);
    assert!(shifted.points[2].x > wire.points[2].x + 1.0);
    assert_eq!(shifted.points[0], wire.points[0]);
    assert_ne!(shifted.phase, wire.phase);
    assert!(shifted.glow > wire.glow);
    assert_eq!(shifted.ornaments[0].color_rgba, [152, 208, 255, 255]);
}

pub(super) const DECOR_PACK: &str = r##"{
    "schemaVersion": 3, "packId": "author.decor", "kind": "world", "version": "1.0.0",
    "names": {"en": "Edge decor", "ru": "Edge decor"},
    "rigs": [{
        "id": "author.drop", "defaultPalette": {"body": "#7A1F1F"},
        "bones": [{"name": "root", "pivot": [0,0], "shapes": [
            {"shape":"ellipse", "cx":0, "cy":0, "rx":2, "ry":4, "colorSlot":"body"}
        ]}]
    }],
    "entities": [{
        "id": "author.piece", "category": "prop", "names": {"en": "Piece", "ru": "Piece"},
        "spawn": {"count": 0}, "flags":{"evictable": true},
        "locomotion": {"kind":"ballistic", "gravityDipS2":580},
        "visual": {"kind":"proceduralRig", "rigId":"author.drop"}
    }],
    "particles": [{"id":"author.drops", "shape":{"kind":"dot"}, "colors":["#880000"]}],
    "decor": [
        {"id":"author.tassel", "kind":"hanger", "attach":["windowTop"],
         "hanger":{"spacingDip":400, "colors":["#7A1F1F"]},
         "cuttable":true, "onCut":{"spawnEntity":"author.piece", "emitParticle":"author.drops", "count":3}},
        {"id":"author.cord", "kind":"strand", "attachTo":["screenTop"],
         "strand":{"segmentDip":10, "sagFraction":0.08, "stiffness":0.4,
            "rope":{"widthDip":5, "colors":["#7A1F1F","#4A0E0E"]},
            "ornaments":[{"everyDip":40, "shape":{"kind":"rig","rigId":"author.drop"},
                          "emitter":{"particle":"author.drops","ratePerSec":2}}]},
         "cut":{"byCursor":true,"minCursorSpeedDipS":600,"piece":"author.piece"}}
    ]
}"##;

fn decor_scene(tag: &str) -> (SimulationWorld, EditablePreset, DesktopObservation) {
    let reg = load_temp_v3_pack(tag, DECOR_PACK);
    let mut world = SimulationWorld::new(834);
    world.set_content_registry(reg);
    let mut scene = make_isolated_summer_scene();
    scene
        .category_selections
        .insert(EntityCategory::Prop, CategorySelection::Auto);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, -640, 640, 360)],
        windows_front_to_back: vec![make_window(9, DesktopRectPx::new(-560, 100, -160, 300))],
        cursor: None,
    };
    (world, scene, obs)
}

#[test]
fn external_hanger_slice_spawns_ballistic_piece_and_particles() -> Result<(), &'static str> {
    use crate::geometry::{CursorSample, DesktopPointPx};
    let (mut world, scene, mut obs) = decor_scene("hanger_cut");
    let prefs = exclusive_prefs("author.decor");
    let def = world
        .content_registry()
        .def_id_for("author.piece")
        .ok_or("piece definition")?;
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: -380, y: 112 },
        observed_ms: 0,
    });
    let first = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(first[0].decor.len(), 2);
    assert_eq!(first[0].decor[0].points[0].x, 280.0);
    assert!(
        !world
            .world_arena()
            .entities()
            .iter()
            .any(|(_, e)| e.def == def)
    );
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: -340, y: 112 },
        observed_ms: 16,
    });
    let cut = step_world(&mut world, 2, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert!(cut[0].decor[0].is_stub);
    assert_eq!(
        cut[0]
            .particles
            .iter()
            .filter(|p| p.appearance.id == "author.drops")
            .count(),
        3
    );
    let (id, piece) = world
        .world_arena()
        .entities()
        .iter()
        .find(|(_, e)| e.def == def)
        .ok_or("missing severed entity")?;
    assert_eq!(piece.monitor, obs.monitors[0].id);
    assert!(matches!(piece.anchor, Anchor::Free));
    assert!(matches!(
        piece.loco,
        crate::world::LocomotionState::Ballistic { resting: false, .. }
    ));
    let [x, y] = piece.kin.pos;
    assert!((x - 280.0).abs() < 1.0 && (112.0..114.0).contains(&y));
    let vy = piece.kin.vel[1];
    assert!(vy > 0.0);
    let _ = step_world(&mut world, 3, FixedTick::HZ_60, &obs, &prefs, &scene);
    let arena = world.world_arena().entities();
    let falling = arena.get(id).ok_or("lost severed entity")?;
    assert!(falling.kin.pos[1] > y && falling.kin.vel[1] > vy);
    assert_eq!(arena.iter().filter(|(_, e)| e.def == def).count(), 1);
    Ok(())
}

#[test]
fn fast_vertical_sweep_only_severs_a_hanger_within_its_width() {
    use crate::geometry::{CursorSample, DesktopPointPx};
    let (world, scene, mut obs) = decor_scene("hanger_sweep");
    let prefs = exclusive_prefs("author.decor");
    for (x, expected) in [(-356, 0), (-360, 1)] {
        let mut simulation = world.clone();
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x, y: 80 },
            observed_ms: 0,
        });
        let _ = step_world(&mut simulation, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x, y: 150 },
            observed_ms: 16,
        });
        let frame = step_world(&mut simulation, 2, FixedTick::HZ_60, &obs, &prefs, &scene);
        assert_eq!(count_frame_entity(&frame[0], "author.piece"), expected);
        assert_eq!(frame[0].decor[0].is_stub, expected == 1);
    }
}

#[test]
fn external_screen_strand_emits_from_rig_ornaments_and_loses_the_cut_segment() {
    use crate::geometry::{CursorSample, DesktopPointPx};
    let (mut world, scene, mut obs) = decor_scene("strand_cut");
    let prefs = exclusive_prefs("author.decor");
    obs.windows_front_to_back.clear();
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: -315, y: 35 },
        observed_ms: 0,
    });
    for frame in 1..10 {
        let _ = step_world(&mut world, frame, 0.05, &obs, &prefs, &scene);
    }
    let first = step_world(&mut world, 10, 0.05, &obs, &prefs, &scene);
    assert_eq!(first[0].decor.len(), 1);
    let wire = &first[0].decor[0];
    assert_eq!(wire.ornaments.len(), 15);
    assert!(wire.ornaments[0].appearance.rig.is_some());
    assert_eq!(
        first[0]
            .particles
            .iter()
            .filter(|p| p.appearance.id == "author.drops")
            .count(),
        15
    );
    assert_eq!(first[0].particles[0].pos, wire.ornaments[0].pos);
    assert_eq!(count_frame_entity(&first[0], "author.piece"), 0);
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: -315, y: 70 },
        observed_ms: 16,
    });
    let cut = step_world(&mut world, 11, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(count_frame_entity(&cut[0], "author.piece"), 1);
    assert_eq!(cut[0].decor.len(), 2);
    assert_eq!(
        cut[0]
            .decor
            .iter()
            .map(|d| d.points.len() - 1)
            .sum::<usize>(),
        wire.points.len() - 2
    );
}

#[test]
fn decor_rejects_non_ballistic_pieces_and_missing_particles() {
    let non_ballistic = DECOR_PACK.replace(r#""kind":"ballistic""#, r#""kind":"staticAnchored""#);
    let missing = DECOR_PACK.replace(
        r#""emitParticle":"author.drops""#,
        r#""emitParticle":"author.missing""#,
    );
    for (pack, field) in [
        (non_ballistic, "cut.piece"),
        (missing, "onCut.emitParticle"),
    ] {
        let error = ContentRegistry::parse_pack_v3_json(&pack)
            .err()
            .unwrap_or_default();
        assert!(
            error.contains(field),
            "expected error for {field}, got {error}"
        );
    }
}

pub(super) const COVER_PACK: &str = r##"{
    "schemaVersion": 3, "packId": "author.cover", "kind": "world", "version": "1.0.0",
    "names": {"en": "Cover", "ru": "Cover"},
    "toggles": [{"id":"author.growth","names": {"en": "Growth", "ru": "Growth"},"default":true,"legacyLayerField":"floraGrowth"}],
    "particles": [
      {"id":"author.dust","shape":{"kind":"dot"},"colors":["#AABBCC"],"windFactor":0,
       "velocityYDipS":[450,450],"onHit":{"depositMedium":"author.dune","depositDip":2}},
      {"id":"author.puff","shape":{"kind":"dot"},"colors":["#FFAABB"]},
      {"id":"author.clump","shape":{"kind":"dot"},"colors":["#00FFAA"],"gravityDipS2":460,
       "onLand":{"depositMedium":"author.dune"}}
    ],
    "weather":[{"when":{"seasons":["summer"]},"precipitation":[
        {"particle":"author.dust","ratePerSecPerKpx":300,"densityPerKpx":400,"intensityFrom":"constant"}]}],
    "surfaceMedia":[
      {"id":"author.dune","seasons":["summer"],"maxHeightDip":5,
       "growthMode":"fallingDeposit","renderStyle":"smoothDrift","slidesOnWindowDrag":true,
       "onWindowDrag":{"shedAsParticle":"author.clump","minDepthDip":0.2},
       "onCursorBrush":{"emitParticle":"author.puff","strength":1},
       "primaryColor":"#112233","highlightColor":"#445566","shadowColor":"#778899",
       "paletteByTheme":{"fluent":{"primary":"#A0B0C0D0"}}},
      {"id":"author.moss","gate":"author.growth","seasons":["summer"],"maxHeightDip":6,
       "growthMode":"rootedGrowth","renderStyle":"smoothDrift","growthRateDipS":2,
       "brushableByCursor":false,"swayWindFactor":0.5,"decayRateDipS":1,
       "primaryColor":"#102030","highlightColor":"#405060","shadowColor":"#708090"}
    ]
}"##;

#[test]
fn pack_cover_growth_gate_palette_and_seasonal_decay() -> Result<(), &'static str> {
    let reg = load_temp_v3_pack("cover_growth", COVER_PACK);
    let mut world = SimulationWorld::new(835);
    world.set_content_registry(reg);
    let prefs = exclusive_prefs("author.cover");
    let mut scene = make_isolated_summer_scene();
    scene.layers.flora_growth = true;
    scene.layers.taskbar_accumulation = false;
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, -640, 640, 360)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let mut tick =
        |index, scene: &EditablePreset| step_world(&mut world, index, 0.05, &obs, &prefs, scene);
    let first = tick(1, &scene);
    let moss = first[0]
        .cover
        .iter()
        .find(|c| c.medium_id == "author.moss")
        .ok_or("no rooted cover")?;
    assert_eq!(moss.primary_rgba, [16, 32, 48, 255]);
    assert_eq!(moss.sway_amp, 1.5);
    assert!((moss.heights[0] - 0.1).abs() < 0.001);
    assert!(!first[0].cover.iter().any(|c| c.medium_id == "author.dune"));
    let next = tick(2, &scene);
    let grown = next[0]
        .cover
        .iter()
        .find(|c| c.medium_id == "author.moss")
        .ok_or("no growth")?;
    assert!((grown.heights[0] - 0.2).abs() < 0.001);
    assert!(grown.wind_phase > moss.wind_phase);
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Winter,
    };
    let winter = tick(3, &scene);
    let fading = winter[0]
        .cover
        .iter()
        .find(|c| c.medium_id == "author.moss")
        .ok_or("abrupt decay")?;
    assert!((fading.heights[0] - 0.15).abs() < 0.001);
    scene.layers.flora_growth = false;
    assert!(
        !tick(4, &scene)[0]
            .cover
            .iter()
            .any(|c| c.medium_id == "author.moss")
    );
    Ok(())
}
