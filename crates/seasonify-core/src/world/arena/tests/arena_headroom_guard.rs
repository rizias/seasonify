use super::*;

#[test]
fn arena_headroom_guard_blocks_maximized_trees_and_night_spawns_fireflies() {
    let mut arena = WorldArena::new();
    let reg = ContentRegistry::with_built_ins();
    let mon = test_mon(1, 0, 1920, 1080);
    let mons = [&mon];
    let conn = [mon.id];
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
    let night = summer_climate(true);
    let wins = [make_test_window(
        1,
        DesktopRectPx::new(0, 0, 1920, 1040),
        true,
    )];

    for t in 1..=60u64 {
        let _ = arena.step_with_context(&ArenaStepContext {
            tick_index: t,
            dt_sec: 0.05,
            world_seed: 42,
            day_of_year: 190,
            scene: &scene,
            climate: &night,
            registry: &reg,
            active_monitors: &mons,
            connected_monitors: &conn,
            windows: &wins,
            visible_ledges: &[],
            active_bird_ids: &[],
            cursor: None,
            ambient_cadence: AmbientCadence::Always,
        });
    }
    let tag = reg.tags().lookup("tree:bark");
    assert!(tag.is_some_and(|tag| {
        arena
            .entities()
            .iter()
            .all(|(_, e)| !e.tags.contains_tag(tag))
    }));
    let def = reg.compiled_for("flora.dandelion");
    assert!(def.is_some_and(|d| {
        arena
            .entities()
            .iter()
            .filter(|(_, ent)| ent.def == d.def_id && ent.monitor == mon.id)
            .count()
            <= 6
    }));

    let mut media = Vec::new();
    let mut ents = Vec::new();
    let mut atmosphere = Vec::new();
    arena.emit_with_context(
        &ArenaEmitContext {
            visible_ledges: &[],
            monitors: std::slice::from_ref(&mon),
            monitor: &mon,
            scene: &scene,
            climate: &night,
            registry: &reg,
        },
        &mut ArenaEmitBuffers {
            out_decor: &mut Vec::new(),
            out_cover: &mut media,
            out_entities: &mut ents,
            out_atmosphere: &mut atmosphere,
        },
    );
    assert!(
        ents.iter()
            .any(|e| e.entity_id.as_ref() == "insect.summer-firefly")
    );
}

#[test]
fn external_pack_v3_entity_executes_behavior_rules_and_on_fail_effect_in_arena() {
    let pack_json = r##"{
      "schemaVersion": 3,
      "packId": "custom-arena-rule-pack",
      "version": "1.0.0",
      "names": {"en": "Arena Rule Pack", "ru": "Тест-пак арены"},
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
          "id": "fox-hunt",
          "priority": 120,
          "interruptible": true,
          "cooldownSec": 2.0,
          "when": { "kind": "always" },
          "action": { "kind": "approachAndInteract", "targetTag": "worm", "stopDistDip": 16.0, "clip": "builtin.meadow-frog.rest" },
          "onFail": [{ "kind": "visualWaveArc", "colorHex": "#FFE066", "rings": 3 }]
        }]
      }]
    }"##;
    let reg = load_single_temp_pack("arena_fail_pack", "custom-fox.pack.json", pack_json);
    let mut arena = WorldArena::new();
    let mon = test_mon(1, 0, 1920, 1080);
    let mons = [&mon];
    let conn = [mon.id];
    let climate = summer_climate(false);
    let mut scene = make_summer_scene();
    for category in EntityCategory::ALL {
        scene
            .category_selections
            .insert(category, CategorySelection::Disabled);
    }
    scene.category_selections.insert(
        EntityCategory::GroundCritter,
        CategorySelection::Only {
            ids: vec!["critter.custom-fox".into()],
        },
    );
    let _ = arena.step_with_context(&ArenaStepContext {
        tick_index: 1,
        dt_sec: 0.05,
        world_seed: 42,
        day_of_year: 190,
        scene: &scene,
        climate: &climate,
        registry: &reg,
        active_monitors: &mons,
        connected_monitors: &conn,
        windows: &[],
        visible_ledges: &[],
        active_bird_ids: &[],
        cursor: None,
        ambient_cadence: AmbientCadence::Always,
    });
    assert_eq!(arena.live_entity_count(), 1);
    assert!(
        !arena.side_effects.visual_waves.is_empty(),
        "Missing target tag must trigger Failed outcome + onFail visual wave!"
    );
}

#[test]
fn approach_and_interact_succeeds_over_multiple_ticks_and_drops_physical_prop_under_gravity() {
    let pack_json = r##"{
      "schemaVersion": 3,
      "packId": "custom-hunt-success-pack",
      "version": "1.0.0",
      "names": {"en": "Hunt & Acorn", "ru": "Охота и жёлудь"},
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
        "locomotion": { "kind": "walker", "walkSpeedDipS": 95.0, "runSpeedDipS": 180.0, "maxJumpGapDip": 40.0 },
        "visual": { "kind": "proceduralRig", "rigId": "builtin.meadow-hare" },
        "behaviors": [{
          "id": "seek-worm-and-drop-acorn",
          "priority": 140,
          "cooldownSec": 3.0,
          "maxDurationSec": 12.0,
          "when": { "kind": "nearEntityWithTag", "tag": "prey:worm", "radiusDip": 1600.0 },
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
    let reg = load_single_temp_pack("arena_hunt_ok", "hedgehog.pack.json", pack_json);
    let mut arena = WorldArena::new();
    let mon = test_mon(1, 0, 1280, 720);
    let mons = [&mon];
    let conn = [mon.id];
    let climate = summer_climate(false);
    let scene = make_summer_scene();

    for tick in 1..=140u64 {
        let _ = arena.step_with_context(&ArenaStepContext {
            tick_index: tick,
            dt_sec: 0.05,
            world_seed: 42,
            day_of_year: 190,
            scene: &scene,
            climate: &climate,
            registry: &reg,
            active_monitors: &mons,
            connected_monitors: &conn,
            windows: &[],
            visible_ledges: &[],
            active_bird_ids: &[],
            cursor: None,
            ambient_cadence: AmbientCadence::Always,
        });
    }
    let Some(acorn_tid) = reg.tags().lookup("prop:acorn") else {
        panic!("prop:acorn tag must be registered");
    };
    let landed_prop = arena.entities().iter().any(|(_, ent)| {
        ent.is_evictable()
            && ent.tags.contains_tag(acorn_tid)
            && matches!(ent.loco, LocomotionState::Ballistic { resting: true, .. })
    });
    assert!(
        landed_prop,
        "ApproachAndInteract must walk to prey:worm and spawn a ballistic evictable prop that lands under gravity"
    );
}

#[test]
fn custom_procedural_rig_and_animated_spritesheet_pack_entities_render_honestly() {
    let tmp = std::env::temp_dir().join(format!("seasonify_vis_v3_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(std::fs::create_dir_all(&tmp).is_ok());
    write_two_frame_test_png(&tmp.join("beetle_strip.png"));

    let pack_json = build_rig_and_sprite_test_pack_json();
    assert!(std::fs::write(tmp.join("rig-and-sprite.pack.json"), pack_json).is_ok());
    let (reg, warnings) = ContentRegistry::load_with_dir(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(warnings.is_empty(), "expected 0 warnings, got {warnings:?}");

    let mut arena = WorldArena::new();
    let mon = test_mon(1, 0, 1024, 768);
    let mons = [&mon];
    let conn = [mon.id];
    let climate = summer_climate(false);
    let scene = make_summer_scene();

    let mut seen_cols = std::collections::BTreeSet::new();
    let mut saw_custom_rig = false;
    for tick in 1..=20u64 {
        let _ = arena.step_with_context(&ArenaStepContext {
            tick_index: tick,
            dt_sec: 0.05,
            world_seed: 42,
            day_of_year: 190,
            scene: &scene,
            climate: &climate,
            registry: &reg,
            active_monitors: &mons,
            connected_monitors: &conn,
            windows: &[],
            visible_ledges: &[],
            active_bird_ids: &[],
            cursor: None,
            ambient_cadence: AmbientCadence::Always,
        });
        let ents = emit_entities_snapshot(&mut arena, &mon, &scene, &climate, &reg);
        assert_emitted_entities(&arena, &reg, &ents);
        record_visual_observations(&ents, &mut seen_cols, &mut saw_custom_rig);
    }
    assert!(
        saw_custom_rig,
        "Custom ProceduralRig must emit EntityVisualKind::Rig"
    );
    assert!(
        seen_cols.contains(&0) && seen_cols.contains(&1),
        "Animated SpriteSheet entity must advance sprite col across frames, saw {seen_cols:?}"
    );

    let mut ents = emit_entities_snapshot(&mut arena, &mon, &scene, &climate, &reg);
    assert!(paint_entities_non_transparent(&mon, ents.clone()));
    for ent in &mut ents {
        ent.alpha = 0.0;
    }
    assert!(!paint_entities_non_transparent(&mon, ents));
}

fn assert_emitted_entities(
    arena: &WorldArena,
    registry: &ContentRegistry,
    entities: &[EntityVisual],
) {
    for visual in entities {
        let Some(live) = arena.entities().get(visual.id) else {
            panic!("frame references a stale instance {:?}", visual.id);
        };
        assert_eq!(visual.def, live.def);
        assert_eq!(registry.def_id_for(&visual.entity_id), Some(live.def));
        assert_eq!(visual.tags, live.tags);
        assert_eq!(visual.stage, live.life.stage);
        assert_eq!(visual.alpha, 1.0);
        if let EntityVisualKind::Sprite { sheet, atlas, .. } = &visual.visual {
            assert_eq!(atlas.as_ref().map(|a| a.id), Some(*sheet));
        }
    }
}

fn load_single_temp_pack(tag: &str, filename: &str, json: &str) -> ContentRegistry {
    let tmp = std::env::temp_dir().join(format!("seasonify_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(std::fs::create_dir_all(&tmp).is_ok());
    assert!(std::fs::write(tmp.join(filename), json).is_ok());
    let (reg, warnings) = ContentRegistry::load_with_dir(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(warnings.is_empty(), "expected 0 warnings, got {warnings:?}");
    reg
}

fn write_two_frame_test_png(path: &std::path::Path) {
    let mut rgba = vec![0u8; 32 * 16 * 4];
    for y in 2..14usize {
        for x in 2..14usize {
            let o0 = (y * 32 + x) * 4;
            rgba[o0..o0 + 4].copy_from_slice(&[240, 80, 40, 255]);
            let o1 = (y * 32 + (x + 16)) * 4;
            rgba[o1..o1 + 4].copy_from_slice(&[50, 190, 240, 255]);
        }
    }
    let png = encode_png_rgba(32, 16, &rgba);
    assert!(std::fs::write(path, png).is_ok());
}

fn build_rig_and_sprite_test_pack_json() -> &'static str {
    r##"{
      "schemaVersion": 3,
      "packId": "custom-visuals-v3",
      "version": "1.0.0",
      "names": {"en": "Custom Rig & Sprite", "ru": "Кастом риг и спрайт"},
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
          "id": "pet.red-panda",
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
