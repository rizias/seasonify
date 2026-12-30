use super::*;

const ECOSYSTEM_S5_S7_S8_S9_S10_PACK_JSON: &str = r##"{
      "schemaVersion": 3,
      "packId": "silent.ecosystem-v3",
      "kind": "world",
      "names": {"en": "Ash & Dandelions World", "ru": "Пепел и одуванчики"},
      "version": "3.0.0",
      "seasons": ["winter", "spring", "summer"],
      "particles": [{
        "id": "silent.ash",
        "shape": { "kind": "flake" },
        "sizeDip": [1.5, 4.0],
        "colors": ["#BFB8AE", "#8C857C"],
        "alpha": [0.5, 0.9],
        "gravityDipS2": 18.0,
        "drag": 0.6,
        "windFactor": 1.2,
        "spinDegS": [-40.0, 40.0],
        "flutter": 0.8,
        "lifetimeSec": [6.0, 12.0],
        "fadeOutSec": 1.5,
        "onLand": { "depositMedium": "silent.ash-layer", "depositDip": 0.02, "splash": null }
      }],
      "surfaceMedia": [{
        "id": "silent.ash-layer",
        "seasons": ["winter", "spring", "summer"],
        "maxHeightDip": 18.0,
        "growthMode": "fallingDeposit",
        "renderStyle": "smoothDrift",
        "decayRateDipS": 0.01,
        "primaryColor": "#D5CEC4",
        "highlightColor": "#EFEAE2",
        "shadowColor": "#9E968C",
        "meltBelowTempC": 2.0,
        "meltRateDipS": 0.15,
        "onCursorBrush": { "emitParticle": "silent.ash", "strength": 0.8 },
        "onWindowDrag": { "shedAsParticle": "silent.ash", "minDepthDip": 2.0 }
      }],
      "atmosphere": [
        { "id": "silent.fog", "kind": "fogBank", "density": 0.6, "colors": ["#CFCBC4", "#8E8A84"], "heightFraction": 0.35, "driftDipS": 14.0, "noiseScale": 0.02 },
        { "id": "silent.sepia", "kind": "tint", "colorHex": "#5A4632", "alpha": 0.12, "blend": "normal" },
        { "id": "silent.clouds", "kind": "cloudBand", "coverage": 0.7, "colors": ["#4E545C", "#2F343B"], "lightning": { "meanIntervalSec": 10.0, "maxAlpha": 0.45, "colorHex": "#E8F4FF" } },
        { "id": "silent.arc", "kind": "rainbow", "durationSec": 45.0 },
        { "id": "silent.wind", "kind": "windStreaks", "density": 0.5, "colorHex": "#E8EEF5" },
        { "id": "silent.frost", "kind": "cornerFrost", "growthRate": 0.05, "colorHex": "#DCEEFF" },
        { "id": "silent.glow", "kind": "glow", "colorHex": "#FFEEAA", "radiusDip": 180.0 }
      ],
      "weather": [{
        "when": { "seasons": ["winter"], "styles": ["snow", "blizzard"] },
        "precipitation": [{ "particle": "silent.ash", "ratePerSecPerKpx": 9.0, "intensityFrom": "precipitation" }],
        "atmosphere": ["silent.fog", "silent.clouds"]
      }],
      "rigs": [{
        "id": "silent.flora-rig",
        "defaultPalette": { "stem": "#5E8C4A", "head": "#F5E663" },
        "bones": [{
          "name": "crown",
          "pivot": [0, 0],
          "shapes": [{ "shape": "ellipse", "cx": 0, "cy": -10, "rx": 6, "ry": 6, "colorSlot": "head" }]
        }]
      }],
      "animations": [
        { "id": "dandelion-sprout", "durationSec": 1.0, "boneTracks": [{ "bone": "crown", "keyframes": [{ "timeSec": 0.0 }, { "timeSec": 1.0 }] }] },
        { "id": "dandelion-flower", "durationSec": 1.0, "boneTracks": [{ "bone": "crown", "keyframes": [{ "timeSec": 0.0 }, { "timeSec": 1.0 }] }] },
        { "id": "dandelion-puff", "durationSec": 1.0, "boneTracks": [{ "bone": "crown", "keyframes": [{ "timeSec": 0.0 }, { "timeSec": 1.0 }] }] }
      ],
      "decor": [
        {
          "id": "grimdark.guts",
          "kind": "strand",
          "attachTo": ["windowTop", "screenTop"],
          "when": { "seasons": [], "weather": [] },
          "strand": {
            "segmentDip": 10.0,
            "sagFraction": 0.18,
            "stiffness": 0.4,
            "windFactor": 0.5,
            "rope": { "widthDip": 5.0, "colors": ["#7A1F1F", "#4A0E0E"] },
            "ornaments": [{
              "everyDip": 40.0,
              "shape": { "kind": "rig", "rigId": "silent.flora-rig" },
              "emitter": { "particle": "silent.ash", "ratePerSec": 0.2 }
            }]
          },
          "cut": { "byCursor": true, "minCursorSpeedDipS": 600.0, "piece": "grimdark.gut-piece" }
        },
        {
          "id": "silent.icicle-hanger",
          "kind": "hanger",
          "attachTo": ["windowTop"],
          "hanger": {
            "growth": { "when": { "kind": "always" }, "rateDipS": 1.2, "maxLenDip": 34.0 },
            "drip": { "particle": "silent.ash", "ratePerSec": 0.4 }
          }
        }
      ],
      "entities": [
        {
          "id": "grimdark.gut-piece",
          "category": "prop",
          "names": {"en": "Cut Piece", "ru": "Обрывок"},
          "locomotion": { "kind": "ballistic", "gravityDipS2": 580.0 },
          "visual": { "kind": "proceduralRig", "rigId": "silent.flora-rig" }
        },
        {
          "id": "silent.seed-bolt",
          "category": "projectile",
          "names": {"en": "Seed Bolt", "ru": "Семечко"},
          "locomotion": {
            "kind": "projectile",
            "speedDipS": 320.0,
            "gravityDipS2": 40.0,
            "homing": 0.35,
            "maxRangeDip": 600.0,
            "onContact": {
              "targetTags": ["flora"],
              "effects": [
                { "kind": "damage", "amount": 5.0, "radiusDip": 24.0, "targetTags": ["flora"] },
                { "kind": "impulseTarget", "impulse": { "kind": "push", "dipS": 90.0 } }
              ]
            }
          },
          "visual": { "kind": "proceduralRig", "rigId": "silent.flora-rig" }
        },
        {
          "id": "silent.dandelion",
          "category": "flora",
          "names": {"en": "Dandelion", "ru": "Одуванчик"},
          "tags": ["flora"],
          "locomotion": { "kind": "staticAnchored", "swayStiffness": 14.0, "swayDamping": 3.5 },
          "sockets": [{ "id": "muzzle-top", "kind": "muzzle", "offsetDip": [0, -16] }],
          "lifecycle": {
            "stages": [
              { "id": "sprout", "clip": "dandelion-sprout", "minSec": 8.0,
                "next": [{ "to": "flower", "when": { "kind": "timer" } }] },
              { "id": "flower", "clip": "dandelion-flower",
                "next": [
                  { "to": "bud", "when": { "kind": "night" } },
                  { "to": "puff", "when": { "kind": "timer", "sec": 14.0 } }
                ] },
              { "id": "bud", "clip": "dandelion-sprout",
                "next": [{ "to": "flower", "when": { "kind": "day" } }] },
              { "id": "puff", "clip": "dandelion-puff",
                "next": [{
                  "to": "gone",
                  "when": {
                    "kind": "any",
                    "items": [
                      { "kind": "cursorPuff" },
                      { "kind": "windAbove", "dipS": 42.0 }
                    ]
                  }
                }],
                "onEnter": [] },
              { "id": "gone",
                "onEnter": [
                  { "kind": "emitParticles", "particle": "builtin.dandelion-seed", "count": 4, "speedDipS": 40.0 },
                  { "kind": "spawnChild", "entity": "silent.dandelion", "offsetDip": [86.0, 0.0] }
                ],
                "despawn": true }
            ],
            "charges": { "max": 6, "regrowSec": 14.0 }
          },
          "emitters": [{
            "particle": "builtin.sakura-petal",
            "ratePerSec": 0.9,
            "fromBone": "crown",
            "when": { "kind": "stageIs", "stage": "puff" }
          }],
          "behaviors": [{
            "id": "turret-burst",
            "priority": 40,
            "cooldownSec": 2.0,
            "maxDurationSec": 120.0,
            "interruptible": true,
            "when": {
              "kind": "all",
              "items": [
                { "kind": "timeOfDay", "window": "day" },
                { "kind": "hasCharge", "min": 1 },
                { "kind": "chance", "perSec": 0.5 },
                { "kind": "not", "inner": { "kind": "hpBelow", "fraction": 0.2 } }
              ]
            },
            "action": {
              "kind": "fireProjectile",
              "projectile": "silent.seed-bolt",
              "targetTags": ["flora"],
              "rangeDip": 420.0,
              "spreadDeg": 8.0,
              "muzzleSocket": "muzzle-top",
              "burst": 2,
              "burstIntervalSec": 0.25
            },
            "onComplete": [
              { "kind": "heal", "amount": 2.0, "radiusDip": 30.0, "targetTags": ["flora"] },
              { "kind": "addTags", "tags": ["fired"], "durationSec": 4.0 },
              { "kind": "removeTags", "tags": ["idle"] },
              { "kind": "cutDecor", "radiusDip": 32.0 },
              { "kind": "detachParts", "impulseDipS": 65.0 }
            ]
          }],
          "visual": { "kind": "proceduralRig", "rigId": "silent.flora-rig" }
        }
      ]
    }"##;

#[test]
fn spec_02_examples_s5_s7_s8_s9_s10_parse_and_validate_cleanly() {
    let pack = match ContentRegistry::parse_pack_v3_json(ECOSYSTEM_S5_S7_S8_S9_S10_PACK_JSON) {
        Ok(p) => p,
        Err(err) => {
            panic!("ecosystem v3 pack with sections 5, 7, 8, 9, 10 must validate: {err}")
        }
    };
    assert_eq!(pack.kind, PackKind::World);
    assert_eq!(pack.atmosphere.len(), 7);
    assert_eq!(pack.decor.len(), 2);
    assert_eq!(pack.entities.len(), 3);

    let mut warnings = Vec::new();
    let reg = ContentRegistry::build_from_packs(vec![pack], None, &mut warnings);
    assert!(warnings.is_empty(), "warnings: {warnings:?}");
    let Some(comp_dandelion) = reg.compiled_for("silent.dandelion") else {
        panic!("silent.dandelion must compile");
    };
    assert_eq!(comp_dandelion.stages.len(), 5);
    assert_eq!(comp_dandelion.max_charges, 6);
    assert_eq!(comp_dandelion.charge_regrow_sec, 14.0);
    assert_eq!(comp_dandelion.emitters.len(), 1);
}

#[test]
fn native_regional_pack_preview_uses_the_embedded_entity_and_rig() -> Result<(), String> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packs/builtin/europe.pack.json");
    let (reg, pack_id) = ContentRegistry::load_preview_file(&path)?;
    let entity = reg.get_entity("robin").ok_or("missing alias")?;
    assert_eq!(entity.pack_id, pack_id);
    let report = validate_pack_file(&path)?;
    assert_eq!(
        (report.format, report.entities_count, report.rigs_count),
        ("pack-v3", 1, 1)
    );
    assert_eq!(reg.catalog_summaries().len(), 32);
    Ok(())
}

fn pose_clip(id: &str, bone: &str) -> serde_json::Value {
    serde_json::json!({"id": id, "durationSec": 1, "boneTracks": [{
        "bone": bone, "keyframes": [{"timeSec": 0}, {"timeSec": 1}]
    }]})
}

fn actor(id: &str, rig: &str, clip: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "category": "groundCritter", "names": {"en": id, "ru": id},
        "locomotion": {"kind":"crawler","crawlSpeedDipS":40.0},
        "visual": {"kind": "proceduralRig", "rigId": rig},
        "behaviors": [{
            "id": "wave", "priority": 50, "cooldownSec": 1, "maxDurationSec": 2,
            "when": {"kind": "always"},
            "action": {"kind": "playClipInPlace", "clip": clip}
        }]
    })
}

fn resolved_pose<'a>(
    reg: &'a ContentRegistry,
    id: &str,
    rig: &str,
) -> Result<&'a str, &'static str> {
    let entity = reg.get_entity(id).ok_or("missing actor")?;
    let crate::world::BehaviorAction::PlayClipInPlace { clip } = &entity.behaviors[0].action else {
        return Err("missing wave action");
    };
    let (_, pose) = reg.clip_by_name(clip).ok_or("missing pose")?;
    assert!(reg.rig(rig).ok_or("missing rig")?.matches_clip(pose));
    Ok(clip)
}

#[test]
fn explicit_clips_load_on_distinct_rigs_across_packs() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("seasonify_v3_clips_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let cases = [
        ("author.first", "builtin.meadow-frog", "extended-hind-leg"),
        ("author.second", "builtin.meadow-hare", "body"),
    ];
    for (id, rig, bone) in cases {
        let pack = serde_json::json!({
            "schemaVersion": 3, "packId": id, "version": "1", "names": {"en": id, "ru": id},
            "animations": [pose_clip(&format!("{id}.wave"), bone)],
            "entities": [actor(&format!("{id}.actor"), rig, &format!("{id}.wave"))]
        });
        let path = dir.join(format!("{id}.pack.json"));
        std::fs::write(&path, pack.to_string())?;
        validate_pack_file(&path)?;
    }
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_dir_all(&dir)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(reg.clip_by_name("author.wave").is_none());
    let mut clips = HashSet::new();
    for (id, rig, _) in cases {
        let clip = resolved_pose(&reg, &format!("{id}.actor"), rig)?;
        assert!(clips.insert(clip));
    }
    Ok(())
}

#[test]
fn explicit_clips_resolve_against_previously_loaded_rigs_and_clips()
-> Result<(), Box<dyn std::error::Error>> {
    let provider = serde_json::json!({
        "schemaVersion": 3, "packId": "author.base", "version": "1", "names": {"en": "Base", "ru": "Base"},
        "rigs": [{"id": "author.rig", "defaultPalette": {"ink": "#123456"}, "bones": [{
            "name": "fin", "shapes": [{"shape": "ellipse", "cx": 0, "cy": 0, "rx": 2, "ry": 3, "colorSlot": "ink"}]
        }]}],
        "animations": [{"id": "author.swim", "durationSec": 1, "boneTracks": [{
            "bone": "fin", "keyframes": [{"timeSec": 0}, {"timeSec": 1}]
        }]}],
        "entities": [actor("author.source", "author.rig", "author.swim")]
    });
    let consumer = serde_json::json!({
        "schemaVersion": 3, "packId": "author.extra", "version": "1", "names": {"en": "Extra", "ru": "Extra"},
        "animations": [pose_clip("author.wave","fin"),pose_clip("author.other-wave","body")],
        "rigs": [{"id": "author.local", "bones": [{"name": "head"}, {"name": "fin"}]}],
        "entities": [
            actor("author.new", "author.rig", "author.wave"),
            actor("author.compatible", "author.rig", "author.swim"),
            actor("author.local-actor", "author.local", "author.swim"),
            actor("author.other", "builtin.meadow-hare", "author.other-wave")
        ]
    });
    let dir = std::env::temp_dir().join(format!("seasonify_v3_provider_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("a.pack.json"), provider.to_string())?;
    std::fs::write(dir.join("b.pack.json"), consumer.to_string())?;
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_dir_all(&dir)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    for (id, rig, authored) in [
        ("author.new", "author.rig", false),
        ("author.compatible", "author.rig", true),
        ("author.local-actor", "author.local", true),
        ("author.other", "builtin.meadow-hare", false),
    ] {
        let clip = resolved_pose(&reg, id, rig)?;
        assert_eq!(clip == "author.swim", authored);
    }
    Ok(())
}
