use super::*;

pub(super) fn percher_motion(id: u32, left: i32, width: i32, height: i32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id),
        display_key: DisplayKey(format!("MON-{id}")),
        friendly_name: format!("Display {id}"),
        bounds: DesktopRectPx::new(left, 0, left + width, height),
        work_area: DesktopRectPx::new(left, 0, left + width, height - 40),
        taskbar_rect: Some(DesktopRectPx::new(left, height - 40, left + width, height)),
        dpi: Dpi { x: 96, y: 96 },
    }
}

pub(super) fn make_window(token: u64, rect: DesktopRectPx) -> WindowSurface {
    WindowSurface {
        id: WindowInstanceId {
            token,
            generation: 1,
        },
        geometry: WindowGeometry {
            visible_frame: rect,
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop: false,
        is_cloaked: false,
        is_minimized: false,
        is_foreground: true,
        is_maximized_with_chrome: false,
    }
}

pub(super) fn make_isolated_summer_scene() -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.precipitation = PrecipitationMode::Off;
    scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.spruce_tree = false;
    scene.layers.icicles_and_shards = false;
    scene.layers.holiday_garlands = false;
    for cat in [
        EntityCategory::Bird,
        EntityCategory::GroundCritter,
        EntityCategory::Insect,
        EntityCategory::Pet,
        EntityCategory::Flora,
        EntityCategory::Vehicle,
        EntityCategory::Prop,
    ] {
        scene
            .category_selections
            .insert(cat, CategorySelection::Disabled);
    }
    scene
}

pub(super) fn exclusive_prefs(id: &str) -> AppPreferences {
    AppPreferences {
        exclusive_world_pack_id: Some(id.into()),
        ..Default::default()
    }
}

pub(super) fn load_temp_v3_pack(tag: &str, pack_json: &str) -> Arc<ContentRegistry> {
    let dir = std::env::temp_dir().join(format!("seasonify_step6_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    assert!(std::fs::write(dir.join("step6.pack.json"), pack_json).is_ok());
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        warnings.is_empty(),
        "expected valid v3 pack without warnings, got: {warnings:?}"
    );
    Arc::new(reg)
}

pub(super) fn step_world(
    world: &mut SimulationWorld,
    tick_index: u64,
    dt_sec: f32,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> Vec<MonitorFrame> {
    world.step(
        FixedTick { tick_index, dt_sec },
        &SimInput {
            observation: obs,
            preferences: prefs,
            active_scene: scene,
        },
    )
}

fn verify_percher_flight_wingbeats(
    world: &mut SimulationWorld,
    id: crate::world::EntityInstanceId,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    x: f32,
) -> Result<(), &'static str> {
    use crate::geometry::WorldPointPx;
    use crate::world::LocomotionState;
    use crate::world::entity::perch::{FlightArc, PerchActivity};
    use std::f32::consts::TAU;

    let dt = FixedTick::HZ_60;
    let bird = world
        .world_arena_mut()
        .entities_mut()
        .get_mut(id)
        .ok_or("missing walker")?;
    let LocomotionState::Perching(motion) = &mut bird.loco else {
        return Err("lost percher");
    };
    let y = bird.kin.pos[1];
    motion.state = PerchActivity::Flying;
    motion.anim_phase = 0.0;
    motion.offset_x = x + 800.0;
    motion.flight = Some(FlightArc::takeoff(
        WorldPointPx { x, y },
        WorldPointPx {
            x: motion.offset_x,
            y,
        },
        100.0,
        0.4,
        245.0,
    ));
    for frame in 1..=120 {
        step_world(world, frame + 31, dt, obs, prefs, scene);
        let bird = world
            .world_arena()
            .entities()
            .get(id)
            .ok_or("missing flyer")?;
        let reg = world.content_registry();
        let def = reg.compiled_by_id(bird.def).ok_or("missing definition")?;
        let pose = bird.anim.sample.evaluate(reg, def);
        let phase = frame as f32 * dt * 22.0;
        let u = (phase / TAU).fract();
        assert!((bird.anim.t - u).abs() < 1e-5);
        if let Some(rig) = def.rig_id.and_then(|rid| reg.rig_by_id(rid)) {
            let tip = rig.bone_index("front-tip").ok_or("missing wing tip")?;
            assert!(
                (pose.bones[usize::from(tip)].offset_dip[1] + 14.5 * phase.sin()).abs() < 0.001
            );
        } else {
            assert_eq!(pose.sprite_row, 1);
            assert_eq!(pose.sprite_col, ((u * 4.0).floor() as u16).min(3));
        }
    }
    Ok(())
}

#[test]
fn percher_wingbeats_and_hops_follow_motion_at_60_hz() -> Result<(), &'static str> {
    use crate::world::LocomotionState;
    use std::f32::consts::TAU;

    let mut scene = make_isolated_summer_scene();
    scene.bird_count = 1;
    scene.layers.titmouse_at_cursor = true;
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec!["global.barn-swallow".into()],
        },
    );
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1920, 1080)],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut world = SimulationWorld::new(42);
    world.set_wall_clock(180, 12);
    let dt = FixedTick::HZ_60;
    step_world(&mut world, 1, dt, &obs, &prefs, &scene);
    let (id, bird) = world
        .world_arena_mut()
        .entities_mut()
        .iter_mut()
        .find(|(_, e)| matches!(e.loco, LocomotionState::Perching(_)))
        .ok_or("missing percher")?;
    let LocomotionState::Perching(motion) = &mut bird.loco else {
        unreachable!()
    };
    motion.stroll_target_x = Some(900.0);
    let mut x = bird.kin.pos[0];
    for frame in 1..=30 {
        step_world(&mut world, frame + 1, dt, &obs, &prefs, &scene);
        let bird = world
            .world_arena()
            .entities()
            .get(id)
            .ok_or("missing walker")?;
        let u = (frame as f32 * dt * 18.0 / TAU).fract();
        assert!((bird.anim.t - u).abs() < 1e-5);
        assert_eq!(bird.kin.pos[0] > x, (0.16..=0.68).contains(&u));
        x = bird.kin.pos[0];
    }
    verify_percher_flight_wingbeats(&mut world, id, &obs, &prefs, &scene, x)
}

#[test]
fn built_in_clouds_obey_holiday_policy_and_rainbow_completes_its_fade() -> Result<(), &'static str>
{
    use crate::{AtmosphereVisual, HolidayPolicy};
    let mut scene = make_isolated_summer_scene();
    scene.layers.storm_cloud = true;
    scene.layers.soft_lightning = true;
    scene.layers.post_rain_rainbow = true;
    scene.holiday_policy = HolidayPolicy::Off;
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 960, 540)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut world = SimulationWorld::new(89);
    let mut samples = Vec::new();
    let mut saw_flash = false;
    let mut previous_x = None;
    for tick in 1..=1700 {
        if tick == 400 {
            scene.holiday_policy = HolidayPolicy::AlwaysOn;
        }
        let frames = step_world(&mut world, tick, 0.05, &obs, &prefs, &scene);
        let mut rainbow = None;
        for layer in &frames[0].atmosphere {
            match layer {
                AtmosphereVisual::StormCloud(cloud) if tick < 400 => {
                    assert_eq!(cloud.lightning_alpha, 0.0);
                    assert!(previous_x.is_none_or(|x| cloud.center.x > x));
                    previous_x = Some(cloud.center.x);
                }
                AtmosphereVisual::StormCloud(cloud) => saw_flash |= cloud.lightning_alpha > 0.0,
                AtmosphereVisual::Rainbow(arc) => rainbow = Some(arc.alpha),
                _ => {}
            }
        }
        if let Some(alpha) = rainbow {
            samples.push(alpha);
        } else if !samples.is_empty() {
            break;
        }
    }
    assert!(previous_x.is_some() && saw_flash);
    let first = samples.first().ok_or("no post-rain rainbow")?;
    let last = samples.last().ok_or("no post-rain rainbow")?;
    assert!(*first < 0.01 && *last < 0.01);
    assert!(samples.iter().any(|a| *a > 0.10));
    assert!(samples.iter().all(|a| (0.0..=0.12).contains(a)));
    let frames = step_world(&mut world, 1701, 0.05, &obs, &prefs, &scene);
    assert!(
        !frames[0]
            .atmosphere
            .iter()
            .any(|v| matches!(v, AtmosphereVisual::Rainbow(_)))
    );
    Ok(())
}

#[test]
fn external_atmosphere_paints_drifting_ground_fog_and_full_screen_tint() -> Result<(), &'static str>
{
    use crate::{
        AtmosphereVisual, RenderThemeId, ScenePainter, SoftwareSurface, WinterScenePainter,
    };

    let reg = load_temp_v3_pack(
        "fog_tint",
        r##"{
        "schemaVersion": 3, "packId": "test.haze", "kind": "world",
        "names": {"en": "Haze", "ru": "Haze"}, "version": "1",
        "atmosphere": [
            {"id":"test.mist","kind":"fogBank","density":0.9,
             "colors":["#8596A8","#CCEEFF"],"heightFraction":0.5,
             "driftDipS":60,"noiseScale":0.03},
            {"id":"test.wash","kind":"tint","colorHex":"#FF0000","alpha":0.2,
             "paletteByTheme":{"fluent":["#00FF00"]},"when":{"timeOfDay":"day"}}
        ],
        "weather":[{"when":{"seasons":["summer"],"modes":["off"]},"atmosphere":["test.mist"]}]
    }"##,
    );
    let mut scene = make_isolated_summer_scene();
    scene.layers.storm_cloud = false;
    scene.layers.flora_growth = false;
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, -320, 320, 180)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = exclusive_prefs("test.haze");
    for (theme, wash) in [
        (RenderThemeId::CompactCozy, [0, 0, 51, 51]),
        (RenderThemeId::NeutralFluent, [0, 51, 0, 51]),
        (RenderThemeId::PixelArt, [0, 0, 51, 51]),
    ] {
        scene.theme = theme;
        let mut world = SimulationWorld::new(1);
        world.set_content_registry(Arc::clone(&reg));
        let frames = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
        let frame = &frames[0];
        assert!(frame.atmosphere.iter().any(
            |v| matches!(v, AtmosphereVisual::Fog {height_px,drift_px,..}
            if *height_px == 90.0 && (*drift_px - 1.0).abs() < 0.001)
        ));
        assert!(
            frame
                .atmosphere
                .iter()
                .any(|v| matches!(v, AtmosphereVisual::Tint { .. }))
        );
        let mut surface = SoftwareSurface::new(320, 180);
        WinterScenePainter::new()
            .draw(frame, &mut surface)
            .map_err(|_| "paint failed")?;
        for x in [0, 160, 319] {
            assert_eq!(surface.pixel_bgra(x, 15), Some(wash));
            let low = surface.pixel_bgra(x, 160).ok_or("missing fog")?;
            assert!(low[0] > 100 && low[3] > 170, "{theme:?} {low:?}");
        }
        let initial = surface.pixels_bgra().to_vec();
        let next = step_world(&mut world, 2, 0.05, &obs, &prefs, &scene);
        WinterScenePainter::new()
            .draw(&next[0], &mut surface)
            .map_err(|_| "paint failed")?;
        assert!(
            initial != surface.pixels_bgra(),
            "drifting fog must change pixels"
        );
    }
    let mut world = SimulationWorld::new(1);
    world.set_content_registry(reg);
    scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    let frames = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert!(frames[0].atmosphere.iter().all(|v| !matches!(
        v,
        AtmosphereVisual::Fog { .. } | AtmosphereVisual::Tint { .. }
    )));
    Ok(())
}
