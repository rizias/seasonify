use super::*;

pub(super) fn base_index() -> KnownContentIndex {
    ContentRegistry::with_built_ins().known_content_index()
}

#[test]
fn rare_spawn_requires_finite_bounded_intervals_and_lifetimes() {
    let index = base_index();
    let validate = |mean_interval_sec, duration_sec| {
        let rule = SpawnRule {
            rare: Some(crate::world::RareSpawnDef {
                mean_interval_sec,
                duration_sec,
            }),
            ..SpawnRule::default()
        };
        validate_spawn_at(&rule, "spawn", &index)
    };
    assert!(validate(1200.0, 90.0).is_ok());
    assert!(validate(0.1, 86_400.0).is_ok());
    assert!(validate(0.09, 1.0).is_err());
    for bad in [-1.0, 0.0, f32::NAN, f32::INFINITY, 86_401.0] {
        assert!(validate(bad, 1.0).is_err());
        assert!(validate(1.0, bad).is_err());
    }
}

#[test]
fn cover_transitions_require_known_medium_and_finite_nonnegative_depth() {
    let mut index = base_index();
    index.media.insert("test.layer".into());
    let validate = |medium: &str, min_depth_dip| {
        let transition = SpawnTransition::FromCover {
            medium: medium.into(),
            min_depth_dip,
        };
        let mut rule = SpawnRule {
            enter: transition,
            ..SpawnRule::default()
        };
        let entering = validate_spawn_at(&rule, "spawn", &index).is_ok();
        std::mem::swap(&mut rule.enter, &mut rule.exit);
        (entering, validate_spawn_at(&rule, "spawn", &index).is_ok())
    };
    assert_eq!(validate("test.layer", 0.0), (true, true));
    for name in ["", " ", "test.unknown"] {
        assert_eq!(validate(name, 1.0), (false, false));
    }
    for depth in [-1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(validate("test.layer", depth), (false, false));
    }
}

pub(super) fn assert_err_contains(raw_json: &str, expected_path: &str) {
    let base = base_index();
    let Err(err) = parse_external_pack_json(raw_json, &base) else {
        panic!("expected validation error containing '{expected_path}', got Ok");
    };
    assert!(
        err.contains(expected_path),
        "expected error containing '{expected_path}', got: {err}"
    );
}

pub(super) fn wrap_pack_with_body(extra_sections: &str, entities_array: &str) -> String {
    format!(
        r#"{{
          "schemaVersion": 3,
          "packId": "author.validator-suite",
          "names": {{"en": "Validator Suite", "ru": "Тест валидатора"}},
          "version": "1.0.0",
          {extra_sections}
          "entities": {entities_array}
        }}"#
    )
}

#[test]
fn validates_carry_drop_deliver_self_assemble_and_follow_actions() {
    let raw = wrap_pack_with_body(
        "",
        r#"[{
          "id": "author.builder-helper",
          "category": "groundCritter",
          "names": {"en": "Builder Helper", "ru": "Помощник"},
          "locomotion": { "kind": "walker", "walkSpeedDipS": 50.0, "runSpeedDipS": 95.0 },
          "behaviors": [
            { "id": "pick", "priority": 50, "cooldownSec": 0.5, "maxDurationSec": 15.0,
              "when": { "kind": "always" },
              "action": { "kind": "carry", "targetTags": ["twig"], "stopDistDip": 12.0, "clip": "core.songbird.idle" } },
            { "id": "drop", "priority": 45, "cooldownSec": 0.5, "maxDurationSec": 10.0,
              "when": { "kind": "carrying", "tag": "twig" },
              "action": { "kind": "dropCarried", "where": { "kind": "socket", "targetTag": "snowman", "socketKind": "attach" } } },
            { "id": "deliver", "priority": 40, "cooldownSec": 1.0, "maxDurationSec": 25.0,
              "when": { "kind": "assemblyMissing", "blueprintTag": "snowman" },
              "action": { "kind": "deliverPart", "partTags": ["twig"], "toBlueprintTag": "snowman", "maxTravelSec": 8.0 } },
            { "id": "assemble", "priority": 35, "cooldownSec": 1.0, "maxDurationSec": 20.0,
              "when": { "kind": "always" },
              "action": { "kind": "selfAssemble", "partTags": ["snowball:large"], "searchRadiusDip": 180.0 } },
            { "id": "follow", "priority": 20, "cooldownSec": 0.5, "maxDurationSec": 30.0,
              "when": { "kind": "always" },
              "action": { "kind": "followTarget", "targetTags": ["pet"], "keepDistDip": 28.0 } }
          ],
          "visual": { "kind": "proceduralRig", "rigId": "builtin.meadow-hare" }
        }]"#,
    );
    let base = base_index();
    assert!(parse_external_pack_json(&raw, &base).is_ok());
}

#[test]
fn rejects_oversized_json_above_8_mib_and_oversized_png_above_4096_px() {
    let base = base_index();
    let huge = " ".repeat(MAX_PACK_FILE_BYTES + 16);
    let Err(err_json) = parse_external_pack_json(&huge, &base) else {
        panic!("JSON > 8 MiB must fail");
    };
    assert!(err_json.contains("8388608"));

    let dir = std::env::temp_dir().join(format!("seasonify_step5_png_bomb_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());

    let mut bomb = vec![0u8; 33];
    bomb[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    bomb[8..12].copy_from_slice(&13u32.to_be_bytes());
    bomb[12..16].copy_from_slice(b"IHDR");
    bomb[16..20].copy_from_slice(&4097u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&4096u32.to_be_bytes());
    assert!(std::fs::write(dir.join("bomb.png"), bomb).is_ok());

    let pack_json = wrap_pack_with_body(
        r#""animations": [{ "id": "a", "durationSec": 0.5, "spriteFrames": [{ "col": 0, "row": 0, "durationSec": 0.5 }] }],"#,
        r#"[{
          "id": "author.bomb-sprite",
          "category": "prop",
          "names": {"en": "Bomb", "ru": "Бомба"},
          "locomotion": { "kind": "staticAnchored" },
          "visual": { "kind": "spriteSheet", "sheetPath": "bomb.png", "frameWPx": 32, "frameHPx": 32 },
          "animMap": { "idle": "a" }
        }]"#,
    );
    let pack_path = dir.join("bomb.pack.json");
    assert!(std::fs::write(&pack_path, pack_json).is_ok());
    let Err(err_png) = validate_pack_file(&pack_path) else {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("PNG > 4096x4096 must fail validate_pack_file");
    };
    let _ = std::fs::remove_dir_all(&dir);
    assert!(err_png.contains("entities[0].visual.sheetPath"));
    assert!(err_png.contains("4097x4096"));
}

#[test]
fn rejects_non_finite_f32_and_out_of_range_speeds_radii_and_durations() {
    let base = base_index();
    let valid_raw = wrap_pack_with_body(
        "",
        r#"[{
          "id": "author.nan-check",
          "category": "pet",
          "names": {"en": "Dog", "ru": "Пёс"},
          "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
          "visual": { "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }
        }]"#,
    );
    let Ok((mut pack, _)) = parse_external_pack_json(&valid_raw, &base) else {
        panic!("baseline pack must parse");
    };
    pack.entities[0].locomotion = LocomotionSpec::Walker {
        walk_speed_dip_s: f32::NAN,
        run_speed_dip_s: 80.0,
        max_jump_gap_dip: 0.0,
        cross_monitors: false,
        fall_safe: true,
    };
    let Err(nan_err) = validate_pack_v3(&pack, &base) else {
        panic!("NaN speed must be rejected");
    };
    assert!(nan_err.contains("entities[0].locomotion.walkSpeedDipS"));

    pack.entities[0].locomotion = LocomotionSpec::Walker {
        walk_speed_dip_s: f32::INFINITY,
        run_speed_dip_s: 80.0,
        max_jump_gap_dip: 0.0,
        cross_monitors: false,
        fall_safe: true,
    };
    let Err(inf_err) = validate_pack_v3(&pack, &base) else {
        panic!("infinite speed must be rejected");
    };
    assert!(inf_err.contains("entities[0].locomotion.walkSpeedDipS"));

    assert_err_contains(
        &wrap_pack_with_body(
            "",
            r#"[{
              "id": "author.fast",
              "category": "pet",
              "names": {"en": "Too Fast", "ru": "Быстрый"},
              "locomotion": { "kind": "walker", "walkSpeedDipS": 20001.0, "runSpeedDipS": 25000.0 },
              "visual": { "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }
            }]"#,
        ),
        "entities[0].locomotion.walkSpeedDipS",
    );

    assert_err_contains(
        &wrap_pack_with_body(
            "",
            r#"[{
              "id": "author.huge-radius",
              "category": "pet",
              "names": {"en": "Huge Radius", "ru": "Радар"},
              "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
              "behaviors": [{
                "id": "scan", "priority": 10, "cooldownSec": 1.0, "maxDurationSec": 5.0,
                "when": { "kind": "cursorWithin", "radiusDip": 10001.0 },
                "action": { "kind": "roamSurface" }
              }],
              "visual": { "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }
            }]"#,
        ),
        "entities[0].behaviors[0].when.radiusDip",
    );

    assert_err_contains(
        &wrap_pack_with_body(
            r#""animations": [{ "id": "long-clip", "durationSec": 86401.0, "boneTracks": [{ "bone": "b", "keyframes": [{ "timeSec": 0.0 }, { "timeSec": 1.0 }] }] }],"#,
            "[]",
        ),
        "animations[0].durationSec",
    );
}

#[test]
fn rejects_predicate_tree_depth_above_4_and_node_count_above_32() {
    let deep_pred = r#"{
      "kind": "not", "inner": {
        "kind": "not", "inner": {
          "kind": "not", "inner": {
            "kind": "not", "inner": {
              "kind": "not", "inner": { "kind": "always" }
            }
          }
        }
      }
    }"#;
    assert_err_contains(
        &wrap_pack_with_body(
            "",
            &format!(
                r#"[{{
                  "id": "author.deep-pred",
                  "category": "pet",
                  "names": {{"en": "Dog", "ru": "Пёс"}},
                  "locomotion": {{ "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 }},
                  "behaviors": [{{
                    "id": "r", "priority": 10, "cooldownSec": 1.0, "maxDurationSec": 5.0,
                    "when": {deep_pred},
                    "action": {{ "kind": "roamSurface" }}
                  }}],
                  "visual": {{ "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }}
                }}]"#
            ),
        ),
        "entities[0].behaviors[0].when",
    );

    let leaves = vec![r#"{ "kind": "always" }"#; 33].join(",");
    assert_err_contains(
        &wrap_pack_with_body(
            "",
            &format!(
                r#"[{{
                  "id": "author.wide-pred",
                  "category": "pet",
                  "names": {{"en": "Dog", "ru": "Пёс"}},
                  "locomotion": {{ "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 }},
                  "behaviors": [{{
                    "id": "r", "priority": 10, "cooldownSec": 1.0, "maxDurationSec": 5.0,
                    "when": {{ "kind": "any", "items": [{leaves}] }},
                    "action": {{ "kind": "roamSurface" }}
                  }}],
                  "visual": {{ "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }}
                }}]"#
            ),
        ),
        "entities[0].behaviors[0].when",
    );
}

#[test]
fn rejects_blueprint_above_256_parts_nesting_above_4_and_parent_cycles() {
    let mut many_parts = Vec::with_capacity(257);
    for i in 0..257usize {
        many_parts.push(format!(r#"{{ "id": "p-{i}", "acceptsTags": ["t"] }}"#));
    }
    assert_err_contains(
        &wrap_pack_with_body(
            &format!(
                r#""blueprints": [{{ "id": "author.too-many", "parts": [{}] }}],"#,
                many_parts.join(",")
            ),
            "[]",
        ),
        "blueprints[0].parts",
    );

    let deep_bp = r#""blueprints": [{
      "id": "author.deep-bp",
      "parts": [
        { "id": "p0" },
        { "id": "p1", "parent": "p0" },
        { "id": "p2", "parent": "p1" },
        { "id": "p3", "parent": "p2" },
        { "id": "p4", "parent": "p3" },
        { "id": "p5", "parent": "p4" }
      ]
    }],"#;
    assert_err_contains(
        &wrap_pack_with_body(deep_bp, "[]"),
        "blueprints[0].parts[5].parent",
    );

    let cycle_bp = r#""blueprints": [{
      "id": "author.cycle-bp",
      "parts": [
        { "id": "p0", "parent": "p1" },
        { "id": "p1", "parent": "p0" }
      ]
    }],"#;
    assert_err_contains(
        &wrap_pack_with_body(cycle_bp, "[]"),
        "blueprints[0].parts[0].parent",
    );
}

#[test]
fn rejects_rig_above_32_bones_above_256_shapes_bone_cycles_and_invalid_hex() {
    let mut bones_33 = Vec::with_capacity(33);
    for i in 0..33usize {
        bones_33.push(format!(
            r#"{{ "name": "b{i}", "shapes": [{{ "shape": "ellipse", "cx": 0, "cy": 0, "rx": 2, "ry": 2, "colorSlot": "c" }}] }}"#
        ));
    }
    assert_err_contains(
        &wrap_pack_with_body(
            &format!(
                r##""rigs": [{{ "id": "author.bones33", "defaultPalette": {{ "c": "#FFFFFF" }}, "bones": [{}] }}],"##,
                bones_33.join(",")
            ),
            "[]",
        ),
        "rigs[0].bones",
    );

    let shapes_257 = vec![
        r#"{ "shape": "ellipse", "cx": 0, "cy": 0, "rx": 2, "ry": 2, "colorSlot": "c" }"#;
        257
    ]
    .join(",");
    assert_err_contains(
        &wrap_pack_with_body(
            &format!(
                r##""rigs": [{{ "id": "author.shapes257", "defaultPalette": {{ "c": "#FFFFFF" }}, "bones": [{{ "name": "root", "shapes": [{shapes_257}] }}] }}],"##
            ),
            "[]",
        ),
        "rigs[0].bones",
    );

    let cycle_rig = r##""rigs": [{
      "id": "author.cycle-rig",
      "defaultPalette": { "c": "#FFFFFF" },
      "bones": [
        { "name": "a", "parent": "b", "shapes": [{ "shape": "ellipse", "cx": 0, "cy": 0, "rx": 2, "ry": 2, "colorSlot": "c" }] },
        { "name": "b", "parent": "a", "shapes": [{ "shape": "ellipse", "cx": 0, "cy": 0, "rx": 2, "ry": 2, "colorSlot": "c" }] }
      ]
    }],"##;
    assert_err_contains(&wrap_pack_with_body(cycle_rig, "[]"), "rigs[0].bones");

    let bad_hex_rig = r##""rigs": [{
      "id": "author.bad-hex",
      "defaultPalette": { "c": "#12ZZ99" },
      "bones": [{ "name": "a", "shapes": [{ "shape": "ellipse", "cx": 0, "cy": 0, "rx": 2, "ry": 2, "colorSlot": "c" }] }]
    }],"##;
    assert_err_contains(
        &wrap_pack_with_body(bad_hex_rig, "[]"),
        "rigs[0].defaultPalette.c",
    );
}
