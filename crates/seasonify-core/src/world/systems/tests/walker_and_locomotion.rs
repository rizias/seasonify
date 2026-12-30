use super::*;

#[test]
fn step6_walker_and_wheeled_cross_seamlessly_between_adjacent_monitors() {
    let reg = load_temp_v3_pack("cross_monitors", cross_monitor_pack_json());
    let mut world = SimulationWorld::new(6002);
    world.set_content_registry(reg);
    let prefs = AppPreferences::default();
    let mut scene = make_isolated_summer_scene();
    scene.category_selections.insert(
        EntityCategory::Prop,
        CategorySelection::Only {
            ids: vec!["custom.m1-launcher".into()],
        },
    );
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["custom.seam-walker".into()],
        },
    );
    scene.category_selections.insert(
        EntityCategory::Vehicle,
        CategorySelection::Only {
            ids: vec!["custom.seam-wheeled".into()],
        },
    );

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![
            percher_motion(1, 0, 640, 480),
            percher_motion(2, 640, 640, 480),
        ],
        windows_front_to_back: vec![make_window(1, DesktopRectPx::new(80, 120, 360, 320))],
        cursor: None,
    };

    let mut walker_crossed_to_m2 = false;
    let mut wheeled_crossed_to_m2 = false;
    for t in 1..=140u64 {
        let frames = step_world(&mut world, t, 0.04, &obs, &prefs, &scene);
        if count_frame_entity(&frames[1], "custom.seam-walker") >= 1 {
            walker_crossed_to_m2 = true;
        }
        if count_frame_entity(&frames[1], "custom.seam-wheeled") >= 1 {
            wheeled_crossed_to_m2 = true;
        }
        if walker_crossed_to_m2 && wheeled_crossed_to_m2 {
            break;
        }
    }
    assert!(
        walker_crossed_to_m2,
        "walker with crossMonitors: true must traverse from Monitor 1 onto Monitor 2"
    );
    assert!(
        wheeled_crossed_to_m2,
        "wheeled entity with crossMonitors: true must traverse from Monitor 1 onto Monitor 2"
    );
}

fn vanished_target_pack_json() -> &'static str {
    r##"{
      "schemaVersion": 3,
      "packId": "custom-step6-vanished",
      "version": "1.0.0",
      "names": {"en": "Vanished Target Pack", "ru": "Исчезнувшая цель"},
      "rigs": [{
        "id": "custom.orb.rig",
        "defaultPalette": { "c": "#74C0FC" },
        "bones": [{
          "name": "root",
          "pivot": [0.0, -6.0],
          "shapes": [{ "shape": "ellipse", "cx": 0.0, "cy": 0.0, "rx": 5.0, "ry": 5.0, "colorSlot": "c" }]
        }]
      }],
      "animations": [{
        "id": "custom.orb.tap",
        "durationSec": 0.02,
        "loopMode": "once",
        "boneTracks": [{ "bone": "root", "keyframes": [{ "timeSec": 0.0, "offset": [0.0, 0.0] }] }]
      }],
      "entities": [
        {
          "id": "custom.fragile-mote",
          "category": "prop",
          "names": {"en": "Fragile Mote", "ru": "Искра"},
          "seasons": ["summer"],
          "tags": ["target:fragile-mote"],
          "spawn": { "count": 1, "surfaces": { "taskbarTop": 1.0 } },
          "locomotion": { "kind": "staticAnchored" },
          "visual": { "kind": "proceduralRig", "rigId": "custom.orb.rig" }
        },
        {
          "id": "custom.early-eater",
          "category": "groundCritter",
          "names": {"en": "Early Eater", "ru": "Первый"},
          "seasons": ["summer"],
          "spawn": { "count": 1, "surfaces": { "taskbarTop": 1.0 } },
          "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
          "visual": { "kind": "proceduralRig", "rigId": "custom.orb.rig" },
          "behaviors": [{
            "id": "instant-consume",
            "priority": 150,
            "cooldownSec": 10.0,
            "when": { "kind": "nearEntityWithTag", "tag": "target:fragile-mote", "radiusDip": 2000.0 },
            "action": { "kind": "approachAndInteract", "targetTag": "target:fragile-mote", "stopDistDip": 2000.0, "clip": "custom.orb.tap" },
            "onComplete": [{ "kind": "impulseTarget", "impulse": { "kind": "despawnConsumed" } }]
          }]
        },
        {
          "id": "custom.late-grabber",
          "category": "pet",
          "names": {"en": "Late Grabber", "ru": "Опоздавший"},
          "seasons": ["summer"],
          "spawn": { "count": 1, "surfaces": { "taskbarTop": 1.0 } },
          "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
          "sockets": [{ "id": "grip", "kind": "carry", "offsetDip": [4.0, -6.0], "capacity": 1 }],
          "visual": { "kind": "proceduralRig", "rigId": "custom.orb.rig" },
          "behaviors": [{
            "id": "try-pickup-vanished",
            "priority": 150,
            "cooldownSec": 4.0,
            "when": { "kind": "nearEntityWithTag", "tag": "target:fragile-mote", "radiusDip": 2000.0 },
            "action": { "kind": "carry", "targetTags": ["target:fragile-mote"], "stopDistDip": 2000.0, "clip": "custom.orb.tap" },
            "onFail": [
              { "kind": "addTags", "tags": ["status:target-vanished-fail"] },
              { "kind": "visualWaveArc", "colorHex": "#FF8787", "rings": 3 }
            ]
          }]
        }
      ]
    }"##
}

#[test]
fn step6_command_to_vanished_target_is_safe_noop_and_resolves_as_failed_with_on_fail() {
    let reg = load_temp_v3_pack("vanished_target", vanished_target_pack_json());
    let mut world = SimulationWorld::new(6003);
    world.set_content_registry(Arc::clone(&reg));
    let prefs = AppPreferences::default();
    let mut scene = make_isolated_summer_scene();
    for cat in [
        EntityCategory::Prop,
        EntityCategory::GroundCritter,
        EntityCategory::Pet,
    ] {
        scene
            .category_selections
            .insert(cat, CategorySelection::Auto);
    }
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1024, 768)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };

    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let f2 = step_world(&mut world, 2, FixedTick::HZ_60, &obs, &prefs, &scene);

    let Some(fail_tid) = reg.tags().lookup("status:target-vanished-fail") else {
        panic!("onFail tag must be interned");
    };
    let Some(grabber_def) = reg.def_id_for("custom.late-grabber") else {
        panic!("late-grabber def must exist");
    };
    let mut saw_failed_grabber = false;
    for (_, ent) in world.world_arena().entities().iter() {
        if ent.def == grabber_def {
            assert!(
                ent.tags.contains_tag(fail_tid),
                "command to vanished target must execute onFail effects on next tick"
            );
            assert!(
                ent.brain.cooldowns[0] > 3.0,
                "failed rule must enter cooldown"
            );
            assert!(ent.carry.is_none());
            saw_failed_grabber = true;
        }
    }
    assert!(saw_failed_grabber);
    assert!(
        f2[0].atmosphere.iter().any(
            |layer| matches!(layer, crate::render::AtmosphereVisual::WaveArc(w)
                if w.rings == 3 && w.color_rgba == [255, 135, 135, 230] && w.progress == 0.0)
        ),
        "onFail visualWaveArc must emit visible sound wave"
    );
}

fn socket_contention_pack_json() -> &'static str {
    r##"{
      "schemaVersion": 3,
      "packId": "custom-step6-socket-race",
      "version": "1.0.0",
      "names": {"en": "Socket Contention Pack", "ru": "Гонка за сокет"},
      "rigs": [{
        "id": "custom.pin.rig",
        "defaultPalette": { "c": "#FFD43B" },
        "bones": [{
          "name": "root",
          "pivot": [0.0, -8.0],
          "shapes": [{ "shape": "ellipse", "cx": 0.0, "cy": 0.0, "rx": 6.0, "ry": 6.0, "colorSlot": "c" }]
        }]
      }],
      "animations": [{
        "id": "custom.pin.pose",
        "durationSec": 0.01,
        "loopMode": "once",
        "boneTracks": [{ "bone": "root", "keyframes": [{ "timeSec": 0.0, "offset": [0.0, 0.0] }] }]
      }],
      "entities": [
        {
          "id": "custom.single-perch-post",
          "category": "flora",
          "names": {"en": "Single Perch Post", "ru": "Столбик"},
          "seasons": ["summer"],
          "tags": ["host:single-pin"],
          "spawn": { "count": 1, "surfaces": { "taskbarTop": 1.0 } },
          "locomotion": { "kind": "staticAnchored" },
          "sockets": [{
            "id": "top_pin",
            "kind": "perch",
            "offsetDip": [0.0, -20.0],
            "capacity": 1
          }],
          "visual": { "kind": "proceduralRig", "rigId": "custom.pin.rig" },
          "behaviors": [{
            "id": "summon-two-contenders",
            "priority": 140,
            "cooldownSec": 60.0,
            "maxDurationSec": 0.01,
            "when": { "kind": "always" },
            "action": { "kind": "playClipInPlace", "clip": "custom.pin.pose" },
            "onComplete": [{
              "kind": "spawnChild",
              "entity": "custom.pin-contender",
              "offsetDip": [0.0, 0.0],
              "velocityDipS": [0.0, 0.0],
              "count": 2
            }]
          }]
        },
        {
          "id": "custom.pin-contender",
          "category": "groundCritter",
          "names": {"en": "Pin Contender", "ru": "Претендент"},
          "seasons": ["summer"],
          "spawn": { "count": 0, "enter": { "kind": "fromParent" } },
          "locomotion": { "kind": "walker", "walkSpeedDipS": 120.0, "runSpeedDipS": 180.0 },
          "visual": { "kind": "proceduralRig", "rigId": "custom.pin.rig" },
          "behaviors": [{
            "id": "dock-single-pin",
            "priority": 160,
            "cooldownSec": 6.0,
            "when": { "kind": "nearEntityWithTag", "tag": "host:single-pin", "radiusDip": 1800.0 },
            "action": {
              "kind": "useSocket",
              "targetTag": "host:single-pin",
              "socketKind": "perch",
              "maxTravelSec": 4.0,
              "dwellSec": 0.08,
              "performClip": "custom.pin.pose"
            },
            "onComplete": [{ "kind": "addTags", "tags": ["socket:won"] }],
            "onFail": [{ "kind": "addTags", "tags": ["socket:lost"] }]
          }]
        }
      ]
    }"##
}

#[test]
fn step6_two_contenders_on_capacity_one_socket_yield_one_succeeded_and_one_failed() {
    let reg = load_temp_v3_pack("socket_race", socket_contention_pack_json());
    let mut world = SimulationWorld::new(6004);
    world.set_content_registry(Arc::clone(&reg));
    let prefs = AppPreferences::default();
    let mut scene = make_isolated_summer_scene();
    scene
        .category_selections
        .insert(EntityCategory::Flora, CategorySelection::Auto);
    scene
        .category_selections
        .insert(EntityCategory::GroundCritter, CategorySelection::Auto);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![percher_motion(1, 0, 1024, 768)],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };

    let _ = step_world(&mut world, 1, 0.02, &obs, &prefs, &scene);
    let _ = step_world(&mut world, 2, 0.02, &obs, &prefs, &scene);

    let Some(post_def) = reg.def_id_for("custom.single-perch-post") else {
        panic!("post def must exist");
    };
    let Some(cont_def) = reg.def_id_for("custom.pin-contender") else {
        panic!("contender def must exist");
    };
    let Some(post_id) = world
        .world_arena()
        .entities()
        .iter()
        .find_map(|(id, e)| (e.def == post_def).then_some(id))
    else {
        panic!("post instance must exist");
    };

    let post_occ = world
        .world_arena()
        .entities()
        .get(post_id)
        .map_or(99, |h| h.assembly.socket_occupancy[0]);
    assert_eq!(
        post_occ, 1,
        "capacity 1 socket occupancy must never exceed 1"
    );

    let docked_count = world
        .world_arena()
        .entities()
        .iter()
        .filter(|(_, e)| {
            e.def == cont_def
                && e.anchor
                    == Anchor::Socket {
                        host: post_id,
                        socket: 0,
                    }
                && e.brain
                    .active
                    .is_some_and(|a| a.phase == EventPhase::Perform)
        })
        .count();
    assert_eq!(
        docked_count, 1,
        "exactly one contender must dock into socket"
    );

    for t in 3..=24u64 {
        let _ = step_world(&mut world, t, 0.02, &obs, &prefs, &scene);
    }
    let Some(won_tid) = reg.tags().lookup("socket:won") else {
        panic!("won tag must exist");
    };
    let Some(lost_tid) = reg.tags().lookup("socket:lost") else {
        panic!("lost tag must exist");
    };
    let winners = count_entities_with_tag(&world, cont_def, won_tid);
    let losers = count_entities_with_tag(&world, cont_def, lost_tid);
    assert_eq!(winners, 1, "first slot contender must finish Succeeded");
    assert_eq!(losers, 1, "second slot contender must finish Failed");
}

pub(super) fn count_entities_with_tag(
    world: &SimulationWorld,
    def_id: crate::world::types::EntityDefId,
    tag_id: crate::world::types::TagId,
) -> usize {
    world
        .world_arena()
        .entities()
        .iter()
        .filter(|(_, e)| e.def == def_id && e.tags.contains_tag(tag_id))
        .count()
}
