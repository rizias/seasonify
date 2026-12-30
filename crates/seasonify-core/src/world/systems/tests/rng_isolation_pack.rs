use super::*;

fn rng_isolation_pack_json() -> &'static str {
    r##"{
      "schemaVersion": 3,
      "packId": "custom-step6-rng-iso",
      "version": "1.0.0",
      "names": {"en": "RNG Isolation Pack", "ru": "Изоляция RNG"},
      "rigs": [{
        "id": "custom.rng.rig",
        "defaultPalette": { "c": "#63E6BE" },
        "bones": [{
          "name": "root",
          "pivot": [0.0, -8.0],
          "shapes": [{ "shape": "ellipse", "cx": 0.0, "cy": 0.0, "rx": 7.0, "ry": 5.0, "colorSlot": "c" }]
        }]
      }],
      "entities": [
        {
          "id": "custom.m1-hopper",
          "category": "groundCritter",
          "names": {"en": "Hopper", "ru": "Прыгун"},
          "seasons": ["summer"],
          "spawn": { "count": 2, "surfaces": { "taskbarTop": 1.0 } },
          "locomotion": {
            "kind": "hopper",
            "hopDistanceDip": 40.0,
            "hopHeightDip": 18.0,
            "restIntervalSec": [0.15, 0.35]
          },
          "visual": { "kind": "proceduralRig", "rigId": "custom.rng.rig" }
        },
        {
          "id": "custom.m2-window-flyer",
          "category": "insect",
          "names": {"en": "M2 Window Flyer", "ru": "Летун окна 2"},
          "seasons": ["summer"],
          "spawn": { "count": 4, "surfaces": { "windowTop": 1.0 } },
          "locomotion": {
            "kind": "freeFlyer",
            "maxSpeedDipS": 95.0,
            "turnRateDegS": 240.0,
            "altitudeBandDip": [20.0, 120.0],
            "wander": 0.9
          },
          "emitters": [{ "particle": "spark", "ratePerSec": 18.0, "burst": 4 }],
          "visual": { "kind": "proceduralRig", "rigId": "custom.rng.rig" }
        }
      ]
    }"##
}

#[test]
fn shared_population_respects_the_desktop_quota_and_recovers_after_cap_changes() {
    let mut world = SimulationWorld::new(42);
    let mut scene = make_isolated_summer_scene();
    let id = "critter.earthworm";
    let category = EntityCategory::GroundCritter;
    scene.category_selections.insert(
        category,
        CategorySelection::Only {
            ids: vec![id.into()],
        },
    );
    let mut obs = DesktopObservation {
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        ..DesktopObservation::default()
    };
    let prefs = AppPreferences::default();
    let frames = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert_eq!(count_frame_entity(&frames[0], id), 4);
    obs.monitors.push(percher_motion(2, 1280, 1280, 720));
    obs.topology_epoch += 1;
    for (tick, cap, counts) in [
        (2, None, [3, 3]),
        (3, Some(9), [5, 4]),
        (4, Some(25), [6, 6]),
        (5, None, [3, 3]),
        (6, Some(0), [0, 0]),
    ] {
        if let Some(cap) = cap {
            scene.category_caps.insert(category, cap);
        } else {
            scene.category_caps.remove(&category);
        }
        let frames = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        assert_eq!(
            frames
                .iter()
                .map(|f| count_frame_entity(f, id))
                .collect::<Vec<_>>(),
            counts
        );
    }
}

#[test]
fn ambient_category_cap_reconciles_across_monitors_after_a_settings_change() {
    let mut world = SimulationWorld::new(42);
    world.set_content_registry(load_temp_v3_pack("ambient_caps", rng_isolation_pack_json()));
    let mut scene = make_isolated_summer_scene();
    let category = EntityCategory::GroundCritter;
    let id = "custom.m1-hopper";
    scene.category_selections.insert(
        category,
        CategorySelection::Only {
            ids: vec![id.into()],
        },
    );
    let obs = DesktopObservation {
        monitors: vec![
            percher_motion(1, 0, 1280, 720),
            percher_motion(2, 1280, 1280, 720),
        ],
        ..DesktopObservation::default()
    };
    let prefs = AppPreferences::default();
    for (tick, cap) in [(1, 4), (2, 1), (3, 0), (4, 3)] {
        scene.category_caps.insert(category, cap);
        let frames = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        let total: usize = frames
            .iter()
            .map(|frame| count_frame_entity(frame, id))
            .sum();
        assert_eq!(total, usize::from(cap));
    }
}

#[test]
fn step6_determinism_and_per_entity_rng_stream_isolation_across_monitors() {
    let reg = load_temp_v3_pack("rng_iso", rng_isolation_pack_json());
    let prefs = AppPreferences::default();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![
            percher_motion(1, 0, 1280, 720),
            percher_motion(2, 1280, 1280, 720),
        ],
        windows_front_to_back: vec![make_window(2, DesktopRectPx::new(1400, 180, 2100, 560))],
        cursor: None,
    };

    let mut scene_without_m2_extra = make_isolated_summer_scene();
    scene_without_m2_extra.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["custom.m1-hopper".into()],
        },
    );

    let mut scene_with_m2_extra = scene_without_m2_extra.clone();
    scene_with_m2_extra.category_selections.insert(
        EntityCategory::Insect,
        CategorySelection::Only {
            ids: vec!["custom.m2-window-flyer".into()],
        },
    );

    let mut world_a1 = SimulationWorld::new(909_2026);
    let mut world_a2 = SimulationWorld::new(909_2026);
    let mut world_b = SimulationWorld::new(909_2026);
    world_a1.set_content_registry(Arc::clone(&reg));
    world_a2.set_content_registry(Arc::clone(&reg));
    world_b.set_content_registry(Arc::clone(&reg));

    let mut saw_m2_extra = false;
    for t in 1..=120u64 {
        let fa1 = step_world(
            &mut world_a1,
            t,
            FixedTick::HZ_60,
            &obs,
            &prefs,
            &scene_with_m2_extra,
        );
        let fa2 = step_world(
            &mut world_a2,
            t,
            FixedTick::HZ_60,
            &obs,
            &prefs,
            &scene_with_m2_extra,
        );
        assert_eq!(
            fa1, fa2,
            "tick {t}: identical seed + input must yield identical frames"
        );
        assert_eq!(
            serde_json::to_vec(&fa1).ok(),
            serde_json::to_vec(&fa2).ok(),
            "tick {t}: serialized MonitorFrames must match byte-for-byte"
        );

        let fb = step_world(
            &mut world_b,
            t,
            FixedTick::HZ_60,
            &obs,
            &prefs,
            &scene_without_m2_extra,
        );
        if count_frame_entity(&fa1[1], "custom.m2-window-flyer") == 4 {
            saw_m2_extra = true;
        }
        assert_eq!(
            fa1[0].entities, fb[0].entities,
            "tick {t}: entities on Monitor 2 must NEVER perturb RNG or positions on Monitor 1"
        );
    }
    assert!(
        saw_m2_extra,
        "Monitor 2 extra entities must actively run during isolation check"
    );
}

fn robot_overflow_pack_json() -> &'static str {
    r##"{
      "schemaVersion": 3,
      "packId": "custom-step6-robot-stress",
      "version": "1.0.0",
      "names": {"en": "Robot Replicator Stress", "ru": "Робот рождает робота"},
      "rigs": [{
        "id": "custom.bot.rig",
        "defaultPalette": { "metal": "#ADB5BD" },
        "bones": [{
          "name": "chassis",
          "pivot": [0.0, -7.0],
          "shapes": [{ "shape": "roundedRect", "x": -6.0, "y": -6.0, "w": 12.0, "h": 12.0, "r": 1.5, "colorSlot": "metal" }]
        }]
      }],
      "animations": [{
        "id": "custom.bot.clone",
        "durationSec": 0.02,
        "loopMode": "once",
        "boneTracks": [{ "bone": "chassis", "keyframes": [{ "timeSec": 0.0, "offset": [0.0, 0.0] }] }]
      }],
      "entities": [
        {
          "id": "custom.scrap-bolt",
          "category": "prop",
          "names": {"en": "Scrap Bolt", "ru": "Болт"},
          "seasons": ["summer"],
          "flags": { "evictable": true, "noBrain": true },
          "spawn": { "count": 24, "surfaces": { "taskbarTop": 1.0 } },
          "locomotion": { "kind": "ballistic", "gravityDipS2": 480.0, "restOnSurface": true },
          "visual": { "kind": "proceduralRig", "rigId": "custom.bot.rig" }
        },
        {
          "id": "custom.replicator-bot",
          "category": "groundCritter",
          "names": {"en": "Replicator Bot", "ru": "Робот-репликатор"},
          "seasons": ["summer"],
          "spawn": { "count": 4, "surfaces": { "taskbarTop": 1.0 } },
          "locomotion": { "kind": "walker", "walkSpeedDipS": 55.0, "runSpeedDipS": 95.0 },
          "visual": { "kind": "proceduralRig", "rigId": "custom.bot.rig" },
          "behaviors": [{
            "id": "clone-every-100ms",
            "priority": 140,
            "cooldownSec": 0.1,
            "maxDurationSec": 0.02,
            "when": { "kind": "always" },
            "action": { "kind": "playClipInPlace", "clip": "custom.bot.clone" },
            "onComplete": [{
              "kind": "spawnChild",
              "entity": "custom.replicator-bot",
              "offsetDip": [14.0, 0.0],
              "velocityDipS": [40.0, 0.0],
              "count": 2
            }]
          }]
        }
      ]
    }"##
}

#[test]
fn step6_robot_spawns_robot_overflow_stress_at_capacity_64_stays_bounded_and_fast() {
    let reg = load_temp_v3_pack("robot_stress", robot_overflow_pack_json());
    let mut world = SimulationWorld::new(6006);
    world.set_content_registry(Arc::clone(&reg));
    world.world_arena_mut().set_entity_capacity(64);
    assert_eq!(world.world_arena().entity_capacity(), 64);

    let prefs = AppPreferences::default();
    let mut scene = make_isolated_summer_scene();
    scene.category_selections.insert(
        EntityCategory::Prop,
        CategorySelection::Only {
            ids: vec!["custom.scrap-bolt".into()],
        },
    );
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["custom.replicator-bot".into()],
        },
    );
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1280, 720)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };

    let start = Instant::now();
    for t in 1..=360u64 {
        let frames = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
        let live = world.world_arena().live_entity_count();
        assert!(
            live <= 64,
            "tick {t}: live entity count {live} exceeded capacity 64"
        );
        assert!(frames[0].entities.len() <= 64);
    }
    let avg_tick_us = start.elapsed().as_micros() / 360;
    assert_eq!(
        world.world_arena().live_entity_count(),
        64,
        "non-evictable replicators must evict scrap bolts and saturate all 64 slots cleanly"
    );
    let Some(bot_def) = reg.def_id_for("custom.replicator-bot") else {
        panic!("replicator def must exist");
    };
    let bot_count = world
        .world_arena()
        .entities()
        .iter()
        .filter(|(_, e)| e.def == bot_def)
        .count();
    assert_eq!(
        bot_count, 64,
        "all 24 evictable scrap bolts must be evicted by non-evictable replicators"
    );
    assert!(
        avg_tick_us < 2_500,
        "expected fast sub-millisecond ticks under overflow stress, got avg {avg_tick_us} us/tick"
    );

    world.world_arena_mut().set_entity_capacity(32);
    assert_eq!(world.world_arena().entity_capacity(), 32);
    for t in 361..=420u64 {
        let _ = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
        assert!(world.world_arena().live_entity_count() <= 32);
    }
}
