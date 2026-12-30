use super::*;

#[test]
fn concurrent_flights_replan_on_arrival_at_the_same_position() {
    use crate::geometry::WorldPointPx;
    use crate::world::LocomotionState;
    use crate::world::entity::perch::FlightArc;
    let mut world = SimulationWorld::new(2403);
    let mut scene = make_isolated_summer_scene();
    scene.bird_count = 2;
    scene
        .category_selections
        .insert(EntityCategory::Bird, CategorySelection::Auto);
    let obs = flock_desktop();
    let prefs = AppPreferences::default();
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let target = WorldPointPx { x: 600.0, y: 180.0 };
    for (_, ent) in world.world_arena_mut().entities_mut().iter_mut() {
        if let LocomotionState::Perching(motion) = &mut ent.loco {
            let mut flight = FlightArc::takeoff(target, target, 40.0, 0.4, 220.0);
            flight.progress = 0.999;
            motion.offset_x = target.x - 100.0;
            motion.flight = Some(flight);
            ent.kin.pos = [target.x, target.y - 1.0];
        }
    }
    for tick in 2..=64 {
        let _ = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        let landed: Vec<_> = world
            .world_arena()
            .entities()
            .iter()
            .filter(
                |(_, ent)| matches!(ent.loco, LocomotionState::Perching(m) if m.flight.is_none()),
            )
            .map(|(_, ent)| ent.kin.pos[0])
            .collect();
        if tick == 2 {
            assert_eq!(landed, [target.x]);
        }
        if let [a, b] = landed.as_slice() {
            assert!((a - b).abs() >= 40.0);
            return;
        }
    }
    panic!("second arrival did not find a free landing position");
}

#[test]
fn nested_spawn_checks_require_approach_and_available_compatible_socket() -> Result<(), &'static str>
{
    let registry = load_temp_v3_pack(
        "spawn_queries",
        r#"{
      "schemaVersion":3, "packId":"custom.spawn", "version":"1",
      "names": {"en": "Spawn", "ru": "Spawn"},
      "entities":[
        {"id":"custom.post", "category":"prop", "names": {"en": "Post", "ru": "Post"},
         "tags":["post"], "locomotion":{"kind":"staticAnchored"},
         "sockets":[{"id":"pin","kind":"perch","offsetDip":[0,-6],"capacity":1,"acceptsTags":["visitor"]}],
         "visual":{"kind":"proceduralRig","rigId":"global.barn-swallow"}},
        {"id":"custom.approacher", "category":"prop", "names": {"en": "Motion", "ru": "Motion"},
         "tags":["moving"], "locomotion":{"kind":"staticAnchored"},
         "visual":{"kind":"proceduralRig","rigId":"global.barn-swallow"}},
        {"id":"custom.visitor", "category":"prop", "names": {"en": "Visitor", "ru": "Visitor"},
         "tags":["visitor"], "locomotion":{"kind":"staticAnchored"},
         "spawn":{"when":{"kind":"all","items":[
           {"kind":"timeOfDay","phase":"day"}, {"kind":"chance","perSec":100},
           {"kind":"not","inner":{"kind":"not","inner":{"kind":"entityWithTagApproaching","tag":"moving","radiusDip":800}}},
           {"kind":"any","items":[{"kind":"chance","perSec":0},
             {"kind":"nearEntityWithTag","tag":"post","radiusDip":800,"requiresFreeSocket":"perch"}]}
         ]}},
         "visual":{"kind":"proceduralRig","rigId":"global.barn-swallow"}}
      ]
    }"#,
    );
    let post = registry.def_id_for("custom.post").ok_or("post")?;
    let mover = registry
        .def_id_for("custom.approacher")
        .ok_or("approacher")?;
    let mut world = SimulationWorld::new(2404);
    world.set_content_registry(registry);
    let mut scene = make_isolated_summer_scene();
    scene.category_selections.insert(
        EntityCategory::Prop,
        CategorySelection::Only {
            ids: vec![
                "custom.post".into(),
                "custom.approacher".into(),
                "custom.visitor".into(),
            ],
        },
    );
    let obs = flock_desktop();
    let prefs = AppPreferences::default();
    let first = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(count_frame_entity(&first[0], "custom.visitor"), 0);
    for (tick, vx, occupied, expected) in [
        (2, 50.0, 0, 1),
        (3, -50.0, 0, 0),
        (4, 50.0, 1, 0),
        (5, 50.0, 0, 1),
    ] {
        for (_, ent) in world.world_arena_mut().entities_mut().iter_mut() {
            if ent.def == post {
                ent.assembly.socket_occupancy[0] = occupied;
            }
            if ent.def == mover {
                ent.kin.pos = [450.0, 680.0];
                ent.kin.vel = [vx, 0.0];
            }
        }
        let frames = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        assert_eq!(
            count_frame_entity(&frames[0], "custom.visitor"),
            expected,
            "tick {tick}"
        );
    }
    Ok(())
}

#[test]
fn world_settings_change_live_caps_counts_gates_and_pack_scope() {
    let reg = load_temp_v3_pack(
        "world_settings",
        r#"{
        "schemaVersion":3,"packId":"demo.zone","names": {"en": "Zone", "ru": "Zone"},"version":"1",
        "toggles":[{"id":"demo.show","names": {"en": "Show", "ru": "Show"},"default":false}],
        "entities":[{"id":"demo.actor","gate":"demo.show","category":"insect","names": {"en": "Test", "ru": "Test"},
            "spawn":{"count":1,"exit":{"kind":"inPlace"}},
            "locomotion":{"kind":"freeFlyer","maxSpeedDipS":30,"turnRateDegS":60,"altitudeBandDip":[20,80]},
            "visual":{"kind":"proceduralRig","rigId":"global.barn-swallow"}}]
    }"#,
    );
    let mut world = SimulationWorld::new(17);
    world.set_content_registry(reg);
    let mut prefs = AppPreferences {
        max_entities: 32,
        ..Default::default()
    };
    world.apply_world_preferences(&prefs);
    let mut scene = make_isolated_summer_scene();
    scene.category_selections.insert(
        EntityCategory::Insect,
        CategorySelection::Only {
            ids: vec!["demo.actor".into()],
        },
    );
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![
            percher_motion(1, 0, 960, 540),
            percher_motion(2, 960, 960, 540),
        ],
        ..Default::default()
    };
    let step = |world: &mut SimulationWorld, scene: &EditablePreset, prefs: &AppPreferences| {
        let tick_index = world.ticks_simulated() + 1;
        step_world(world, tick_index, FixedTick::HZ_60, &obs, prefs, scene)
    };
    step(&mut world, &scene, &prefs);
    assert_eq!(world.telemetry().live_entities, 0);
    scene.pack_toggles.insert("demo.show".into(), true);
    scene.entity_counts.insert("demo.actor".into(), 12);
    let frames = step(&mut world, &scene, &prefs);
    assert!(
        frames
            .iter()
            .all(|frame| count_frame_entity(frame, "demo.actor") == 12)
    );
    let telemetry = world.telemetry();
    assert_eq!(telemetry.entity_capacity, 32);
    assert_eq!(telemetry.live_entities_by_pack["demo.zone"], 24);
    world.set_max_entities(1);
    assert_eq!(world.telemetry().entity_capacity, 16);
    assert_eq!(world.telemetry().live_entities, 16);
    prefs.disabled_pack_ids.push("demo.zone".into());
    world.apply_world_preferences(&prefs);
    step(&mut world, &scene, &prefs);
    assert_eq!(world.telemetry().live_entities, 0);
    prefs.disabled_pack_ids.clear();
    world.apply_world_preferences(&prefs);
    scene.entity_counts.clear();
    step(&mut world, &scene, &prefs);
    assert_eq!(world.telemetry().live_entities, 2);
    scene.entity_counts.insert("demo.actor".into(), 0);
    step(&mut world, &scene, &prefs);
    assert_eq!(world.telemetry().live_entities, 0);
}

#[test]
fn precipitation_scales_with_density_and_zero_releases_live_particles() {
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1920, 1080)],
        ..Default::default()
    };
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.precipitation = PrecipitationMode::Snow;
    let prefs = AppPreferences::default();
    let mut populations = Vec::new();
    for density in [100, 200] {
        let mut world = SimulationWorld::new(42);
        scene.particle_density_pct = density;
        step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
        let live = world.telemetry().live_particles;
        assert!(live > 0);
        populations.push(live);
        scene.particle_density_pct = 0;
        step_world(&mut world, 2, FixedTick::HZ_60, &obs, &prefs, &scene);
        assert_eq!(world.telemetry().live_particles, 0);
    }
    assert!(populations[1] >= 2 * populations[0]);
}

const STEP6_SPAWN_GATE_PACK_JSON: &str = r##"{
      "schemaVersion": 3,
      "packId": "custom-step6-spawn-gate",
      "version": "1.0.0",
      "names": {"en": "Spawn Gate Pack", "ru": "Тест спавна"},
      "toggles": [{
        "id": "custom.lantern-gate",
        "names": {"en": "Lanterns", "ru": "Фонарики"},
        "default": true,
        "legacyLayerField": "microEvents"
      }],
      "rigs": [{
        "id": "custom.lantern.rig",
        "defaultPalette": { "core": "#FFE066" },
        "bones": [{
          "name": "root",
          "pivot": [0.0, -6.0],
          "shapes": [{ "shape": "ellipse", "cx": 0.0, "cy": 0.0, "rx": 5.0, "ry": 5.0, "colorSlot": "core" }]
        }]
      }],
      "entities": [{
        "id": "custom.night-lantern",
        "gate": "custom.lantern-gate",
        "category": "insect",
        "names": {"en": "Night Lantern", "ru": "Ночной светлячок"},
        "seasons": ["summer"],
        "spawn": {
          "count": 3,
          "seasons": ["summer"],
          "timeOfDay": "night",
          "surfaces": { "taskbarTop": 1.0 },
          "enter": { "kind": "inPlace" },
          "exit": { "kind": "inPlace" }
        },
        "locomotion": {
          "kind": "freeFlyer",
          "maxSpeedDipS": 48.0,
          "turnRateDegS": 160.0,
          "altitudeBandDip": [24.0, 90.0]
        },
        "visual": { "kind": "proceduralRig", "rigId": "custom.lantern.rig" }
      }]
    }"##;

#[test]
fn step6_spawn_count_per_monitor_and_exit_on_season_time_gate_and_unplug() {
    let reg = load_temp_v3_pack("spawn_exit", STEP6_SPAWN_GATE_PACK_JSON);
    let mut world = SimulationWorld::new(6001);
    world.set_content_registry(reg);
    let prefs = AppPreferences::default();
    let mut scene = make_isolated_summer_scene();
    scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    scene.category_selections.insert(
        EntityCategory::Insect,
        CategorySelection::Only {
            ids: vec!["custom.night-lantern".into()],
        },
    );
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![
            percher_motion(1, 0, 1280, 720),
            percher_motion(2, 1280, 1280, 720),
        ],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };

    let f_night = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(count_frame_entity(&f_night[0], "custom.night-lantern"), 3);
    assert_eq!(count_frame_entity(&f_night[1], "custom.night-lantern"), 3);
    assert_eq!(world.world_arena().live_entity_count(), 6);

    scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
    let f_day = step_world(&mut world, 2, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(count_frame_entity(&f_day[0], "custom.night-lantern"), 0);
    assert_eq!(count_frame_entity(&f_day[1], "custom.night-lantern"), 0);
    assert_eq!(world.world_arena().live_entity_count(), 0);

    scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    let _ = step_world(&mut world, 3, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(world.world_arena().live_entity_count(), 6);

    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Autumn,
    };
    let _ = step_world(&mut world, 4, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(world.world_arena().live_entity_count(), 0);

    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    let _ = step_world(&mut world, 5, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(world.world_arena().live_entity_count(), 6);

    obs.topology_epoch = 2;
    obs.monitors.truncate(1);
    let _ = step_world(&mut world, 6, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(world.world_arena().live_entity_count(), 3);

    scene.layers.micro_events = false;
    let _ = step_world(&mut world, 7, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(world.world_arena().live_entity_count(), 0);
}

const CROSS_MONITOR_PACK_JSON: &str = r##"{
      "schemaVersion": 3,
      "packId": "custom-step6-cross-mon",
      "version": "1.0.0",
      "names": {"en": "Cross Monitor Pack", "ru": "Переход мониторов"},
      "rigs": [{
        "id": "custom.rover.rig",
        "defaultPalette": { "hull": "#52B788" },
        "bones": [{
          "name": "root",
          "pivot": [0.0, -8.0],
          "shapes": [{ "shape": "roundedRect", "x": -10.0, "y": -6.0, "w": 20.0, "h": 12.0, "r": 2.0, "colorSlot": "hull" }]
        }]
      }],
      "animations": [{
        "id": "custom.rover.pulse",
        "durationSec": 0.02,
        "loopMode": "once",
        "boneTracks": [{ "bone": "root", "keyframes": [{ "timeSec": 0.0, "offset": [0.0, 0.0] }] }]
      }],
      "entities": [
        {
          "id": "custom.m1-launcher",
          "category": "prop",
          "names": {"en": "Launcher", "ru": "Старт"},
          "seasons": ["summer"],
          "spawn": {
            "count": 1,
            "surfaces": { "windowTop": 1.0 }
          },
          "locomotion": { "kind": "staticAnchored" },
          "visual": { "kind": "proceduralRig", "rigId": "custom.rover.rig" },
          "behaviors": [{
            "id": "launch-once",
            "priority": 140,
            "cooldownSec": 60.0,
            "maxDurationSec": 0.02,
            "when": { "kind": "always" },
            "action": { "kind": "playClipInPlace", "clip": "custom.rover.pulse" },
            "onComplete": [
              { "kind": "spawnChild", "entity": "custom.seam-walker", "offsetDip": [120.0, 320.0], "velocityDipS": [260.0, 0.0], "count": 1 },
              { "kind": "spawnChild", "entity": "custom.seam-wheeled", "offsetDip": [140.0, 320.0], "velocityDipS": [300.0, 0.0], "count": 1 }
            ]
          }]
        },
        {
          "id": "custom.seam-walker",
          "category": "groundCritter",
          "names": {"en": "Seam Walker", "ru": "Ходок"},
          "seasons": ["summer"],
          "spawn": { "count": 0, "enter": { "kind": "fromParent" } },
          "locomotion": {
            "kind": "walker",
            "walkSpeedDipS": 280.0,
            "runSpeedDipS": 340.0,
            "crossMonitors": true
          },
          "visual": { "kind": "proceduralRig", "rigId": "custom.rover.rig" },
          "behaviors": [{
            "id": "march-east",
            "priority": 120,
            "cooldownSec": 0.1,
            "maxDurationSec": 10.0,
            "when": { "kind": "always" },
            "action": { "kind": "patrol", "waypoints": { "kind": "band", "minFraction": 0.85, "maxFraction": 0.95 } }
          }]
        },
        {
          "id": "custom.seam-wheeled",
          "category": "vehicle",
          "names": {"en": "Seam Cart", "ru": "Тележка"},
          "seasons": ["summer"],
          "spawn": { "count": 0, "enter": { "kind": "fromParent" } },
          "locomotion": {
            "kind": "wheeled",
            "cruiseSpeedDipS": 320.0,
            "accelDipS2": 800.0,
            "wheelRadiusDip": 6.0,
            "crossMonitors": true,
            "enterExitOffscreen": false,
            "direction": "leftToRight"
          },
          "visual": { "kind": "proceduralRig", "rigId": "custom.rover.rig" }
        }
      ]
    }"##;

pub(super) fn cross_monitor_pack_json() -> &'static str {
    CROSS_MONITOR_PACK_JSON
}
