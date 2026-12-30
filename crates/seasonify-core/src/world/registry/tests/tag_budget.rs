use super::*;

#[test]
fn merged_tag_budget_rejects_an_overflowing_socket_before_registration() -> Result<(), String> {
    use crate::world::MAX_TAG_BITS;
    let existing = ContentRegistry::with_built_ins().tags().len();
    let tags: Vec<_> = (existing..MAX_TAG_BITS)
        .map(|n| serde_json::json!({"id":format!("author.tag{n}")}))
        .collect();
    let declarations = ContentRegistry::parse_pack_v3_json(
        &serde_json::json!({
            "schemaVersion":3, "packId":"author.tags", "version":"1",
            "names": {"en": "Tags", "ru": "Tags"}, "tags":tags, "entities":[]
        })
        .to_string(),
    )?;
    let restricted = ContentRegistry::parse_pack_v3_json(
        r#"{
        "schemaVersion":3, "packId":"author.restricted", "version":"1",
        "names": {"en": "Restricted", "ru": "Restricted"},
        "entities":[{"id":"author.host","category":"flora","names": {"en": "Host", "ru": "Host"},
            "locomotion":{"kind":"staticAnchored"},
            "visual":{"kind":"proceduralRig","rigId":"builtin.spruce-tree"},
            "sockets":[{"id":"seat","kind":"seat","acceptsTags":["author.only"]}]}]
    }"#,
    )?;
    let mut warnings = Vec::new();
    let registry =
        ContentRegistry::build_from_packs(vec![declarations, restricted], None, &mut warnings);
    assert_eq!(registry.tags().len(), MAX_TAG_BITS);
    assert!(registry.tags().lookup("author.only").is_none());
    assert!(registry.get_entity("author.host").is_none());
    assert!(
        warnings.iter().any(|w| w.contains("257 distinct tags")),
        "{warnings:?}"
    );
    Ok(())
}

#[test]
fn default_pack_selection_preserves_saved_preferences() -> Result<(), serde_json::Error> {
    let mut defaults = crate::config::AppPreferences::default();
    assert_eq!(defaults.flora_pack_id, "builtin-birch-spruce");
    assert_eq!(defaults.active_calendar_ids, ["builtin-secular-new-year"]);
    defaults.flora_pack_id = "custom.flora".to_owned();
    defaults.active_calendar_ids.clear();
    let saved = serde_json::to_string(&defaults)?;
    assert_eq!(
        serde_json::from_str::<crate::config::AppPreferences>(&saved)?,
        defaults
    );
    Ok(())
}

#[test]
fn builtin_core_pack_v3_loads_via_unified_validator_and_matches_all_20_scene_layers() {
    let reg = ContentRegistry::with_built_ins();
    assert_eq!(reg.toggles().len(), 20);
    assert_eq!(reg.catalog_summaries().len(), 32);

    let Ok(layers_val) = serde_json::to_value(SceneLayers::default()) else {
        panic!("SceneLayers::default() must serialize");
    };
    let Some(layers_obj) = layers_val.as_object() else {
        panic!("SceneLayers JSON must be an object");
    };
    assert_eq!(layers_obj.len(), 20);

    let mut mapped: BTreeMap<String, bool> = BTreeMap::new();
    for toggle in reg.toggles() {
        let Some(field) = &toggle.legacy_layer_field else {
            panic!(
                "core.pack.json toggle '{}' missing legacyLayerField",
                toggle.id
            );
        };
        assert!(
            mapped.insert(field.clone(), toggle.default).is_none(),
            "duplicate legacyLayerField '{field}'"
        );
    }
    for (field_key, default_val) in layers_obj {
        let Some(&toggle_default) = mapped.get(field_key) else {
            panic!("SceneLayers field '{field_key}' missing from core.pack.json toggles");
        };
        assert_eq!(
            Some(toggle_default),
            default_val.as_bool(),
            "default mismatch on SceneLayers field '{field_key}'"
        );
    }

    let Some((_, snowman_bp)) = reg.blueprint_by_name("builtin.snowman") else {
        panic!("core.pack.json must register builtin.snowman blueprint");
    };
    assert_eq!(snowman_bp.parts.len(), 7);
    assert!(snowman_bp.cascade);
    assert!(!reg.particles().is_empty());
    assert!(!reg.weather_mappings().is_empty());
    assert!(!reg.atmosphere_layers().is_empty());
    assert!(reg.surface_medium("snow").is_some());
}

#[test]
fn short_surface_names_resolve_to_the_embedded_media() {
    let reg = ContentRegistry::with_built_ins();
    for alias in ["snow", "leaves", "grass"] {
        let medium = reg
            .surface_medium(alias)
            .unwrap_or_else(|| panic!("missing {alias}"));
        assert_eq!(medium.id, format!("builtin.{alias}"));
        assert_eq!(reg.medium_id_for(alias), reg.medium_id_for(&medium.id));
    }
}

const GRIMDARK_S1_S3_S4_S6_S11_S12_PACK_JSON: &str = r##"{
      "schemaVersion": 3,
      "packId": "author.grimdark",
      "kind": "addon",
      "names": {"en": "Grimdark Addon", "ru": "Мрачный мир"},
      "version": "1.0.0",
      "author": "Magos Biologis",
      "description": "Spec 02 sections 1, 3, 4, 6, 11, 12 reference pack",
      "regions": [],
      "seasons": ["autumn", "winter"],
      "tags": [{ "id": "prey:worm", "descriptionEn": "Burrowing prey" }],
      "toggles": [{
        "id": "grimdark.servo-patrol",
        "names": {"en": "Servo Patrol", "ru": "Сервочерепа"},
        "default": true,
        "legacyLayerField": null
      }],
      "rigs": [{
        "id": "grimdark.skull-rig",
        "defaultPalette": { "bone": "#D8D2C5", "lens": "#D92B2B" },
        "paletteByTheme": {
          "fluent": { "bone": "#FFFFFF" },
          "pixelArt": { "bone": "#E0E0E0" }
        },
        "bones": [
          { "name": "cranium", "pivot": [0, 0], "shapes": [
            { "shape": "ellipse", "cx": 0, "cy": -6, "rx": 6, "ry": 6, "colorSlot": "bone" }
          ]},
          { "name": "trunk", "parent": "cranium", "pivot": [0, 4], "shapes": [
            { "shape": "ellipse", "cx": 2, "cy": -6, "rx": 2, "ry": 2, "colorSlot": "lens" }
          ]}
        ]
      }],
      "animations": [
        { "id": "skull-idle", "durationSec": 1.2, "boneTracks": [
          { "bone": "cranium", "keyframes": [{ "timeSec": 0.0 }, { "timeSec": 1.2 }] }
        ]},
        { "id": "skull-fly", "durationSec": 0.8, "boneTracks": [
          { "bone": "cranium", "keyframes": [{ "timeSec": 0.0 }, { "timeSec": 0.8, "offset": [0, -2] }] }
        ]},
        { "id": "skull-scan", "durationSec": 1.0, "boneTracks": [
          { "bone": "cranium", "keyframes": [{ "timeSec": 0.0 }, { "timeSec": 1.0, "rotationDeg": 12 }] }
        ]},
        { "id": "nurse-walk", "durationSec": 0.6, "spriteFrames": [
          { "col": 0, "row": 0, "durationSec": 0.3 },
          { "col": 1, "row": 0, "durationSec": 0.3 }
        ]}
      ],
      "blueprints": [{
        "id": "grimdark.throne-blueprint",
        "parts": [
          { "id": "base", "acceptsTags": ["part:plinth"], "socket": { "offsetDip": [0, 0] }, "strength": 900, "required": true },
          { "id": "spire", "acceptsTags": ["part:spire"], "parent": "base", "socket": { "offsetDip": [0, -34] }, "strength": 420, "required": true }
        ],
        "cascade": true
      }],
      "entities": [
        {
          "id": "grimdark.servo-skull",
          "aliases": ["legacy.servo-skull"],
          "gate": "grimdark.servo-patrol",
          "category": "bird",
          "names": {"en": "Servo-Skull", "ru": "Сервочереп"},
          "tags": ["flyer", "team:imperium"],
          "sizeDip": [28, 24],
          "scaleRange": [0.9, 1.1],
          "genomeRanges": { "sizeJitter": [0.9, 1.1], "tempoRange": [0.8, 1.2] },
          "zLayer": 12,
          "flags": { "evictable": false, "persistent": true },
          "spawn": {
            "count": 2,
            "surfaces": { "taskbarTop": 1, "windowTop": 2, "screenBottom": 1 },
            "seasons": ["autumn", "winter"],
            "weather": ["snow", "blizzard"],
            "timeOfDay": "night",
            "when": { "kind": "always" },
            "rare": { "meanIntervalSec": 1200, "durationSec": 90 },
            "enter": { "kind": "offscreenEdge" },
            "exit": { "kind": "offscreenEdge" }
          },
          "locomotion": {
            "kind": "freeFlyer",
            "maxSpeedDipS": 140,
            "turnRateDegS": 180,
            "altitudeBandDip": [30, 160],
            "altitudeFrom": "surface",
            "wander": 0.5
          },
          "sockets": [
            { "id": "branch-1", "kind": "perch", "offsetDip": [-14, -60], "capacity": 1, "acceptsTags": ["flyer"] },
            { "id": "trunk", "kind": "cling", "bone": "trunk", "capacity": 1 },
            { "id": "gun", "kind": "muzzle", "offsetDip": [18, -4] }
          ],
          "behaviors": [],
          "health": {
            "max": 30,
            "regenPerSec": 0,
            "onDeath": [{ "kind": "visualWaveArc", "colorHex": "#FF4422", "rings": 2 }]
          },
          "blueprint": "grimdark.throne-blueprint",
          "emitters": [],
          "visual": {
            "kind": "proceduralRig",
            "rigId": "grimdark.skull-rig",
            "palette": { "bone": "#F2F2EE" },
            "paletteByTheme": {
              "fluent": { "bone": "#FFFFFF" },
              "pixelArt": { "bone": "#EEEEEE" }
            }
          },
          "animMap": { "idle": "skull-idle", "move": "skull-fly", "interact": "skull-scan" }
        },
        {
          "id": "grimdark.nurse-sprite",
          "category": "structure",
          "names": {"en": "Shrine Nurse", "ru": "Статуя"},
          "locomotion": { "kind": "staticAnchored", "swayStiffness": 10, "swayDamping": 3 },
          "visual": {
            "kind": "spriteSheet",
            "sheetPath": "nurse.png",
            "frameWPx": 64,
            "frameHPx": 96,
            "pivotPx": [32, 92],
            "pixelArt": false
          },
          "animMap": { "idle": "nurse-walk" }
        },
        {
          "id": "grimdark.plinth-part",
          "category": "part",
          "names": {"en": "Plinth Part", "ru": "Плита"},
          "tags": ["part:plinth"],
          "locomotion": { "kind": "ballistic", "gravityDipS2": 520, "drag": 0.1, "bounce": 0.25, "spin": 15, "restOnSurface": true },
          "visual": { "kind": "proceduralRig", "rigId": "grimdark.skull-rig" }
        }
      ]
    }"##;

fn assert_compiled_servo_skull(reg: &ContentRegistry) {
    let Some(by_alias) = reg.get_entity("legacy.servo-skull") else {
        panic!("aliases must resolve to canonical EntityDef");
    };
    assert_eq!(by_alias.id, "grimdark.servo-skull");

    let Some(comp) = reg.compiled_for("legacy.servo-skull") else {
        panic!("CompiledEntityDef must resolve via alias");
    };
    assert!(comp.flags.contains(EntityFlags::PERSISTENT));
    assert!(!comp.flags.contains(EntityFlags::EVICTABLE));
    assert!(comp.gate.is_some());
    assert!(comp.blueprint_id.is_some());
    assert_eq!(comp.max_hp, Some(30.0));
    assert_eq!(comp.sockets.len(), 3);
    assert!(!comp.tag_mask.is_empty());
    assert_eq!(comp.genome_ranges.size_jitter, [0.9, 1.1]);
}

#[test]
fn spec_02_examples_s1_s3_s4_s6_s11_s12_parse_validate_and_compile_in_registry() {
    let dir = std::env::temp_dir().join(format!("seasonify_step5_grimdark_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());

    let png = encode_png_rgba(128, 96, &vec![220u8; 128 * 96 * 4]);
    assert!(std::fs::write(dir.join("nurse.png"), png).is_ok());
    let pack_path = dir.join("grimdark.pack.json");
    assert!(std::fs::write(&pack_path, GRIMDARK_S1_S3_S4_S6_S11_S12_PACK_JSON).is_ok());

    let Ok(report) = validate_pack_file(&pack_path) else {
        panic!("grimdark spec-02 pack must validate on disk");
    };
    assert_eq!(report.format, "pack-v3");
    assert_eq!(report.entities_count, 3);
    assert_eq!(report.atlases_checked, 1);

    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_compiled_servo_skull(&reg);
}
