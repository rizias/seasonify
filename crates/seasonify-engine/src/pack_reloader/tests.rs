use super::*;

pub(super) fn sample_pet_pack_json(english_name: &str) -> String {
    format!(
        r#"{{
          "schemaVersion": 3,
          "packId": "hot-reload-pet",
          "version": "1.0.0",
          "names": {{"en": "{english_name}", "ru": "Горячая перезагрузка"}},
          "animations": [{{
            "id": "hot.pet.walk",
            "durationSec": 0.4,
            "loopMode": "loop",
            "spriteFrames": [
              {{ "col": 0, "row": 0, "durationSec": 0.2 }},
              {{ "col": 1, "row": 0, "durationSec": 0.2 }}
            ]
          }}],
          "entities": [{{
            "id": "pet.hot-reload-kitten",
            "category": "pet",
            "names": {{"en": "{english_name}", "ru": "Котёнок"}},
            "regionLabels": {{"en": "Test", "ru": "Тест"}},
            "regions": ["*"],
            "seasons": ["winter", "summer"],
            "tags": ["pet"],
            "locomotion": {{ "kind": "walker", "walkSpeedDipS": 48.0, "runSpeedDipS": 118.0, "maxJumpGapDip": 90.0 }},
            "visual": {{
              "kind": "spriteSheet",
              "sheetPath": "sprites/hot_pet.png",
              "frameWPx": 16,
              "frameHPx": 16,
              "pixelArt": true
            }},
            "animMap": {{ "move": "hot.pet.walk" }},
            "behaviors": []
          }}]
        }}"#
    )
}

pub(super) fn setup_hot_reload_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "seasonify_pack_hot_reload_{tag}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(dir.join("sprites")).is_ok());
    let rgba = vec![255u8; 32 * 16 * 4];
    let png = seasonify_core::encode_png_rgba(32, 16, &rgba);
    assert!(std::fs::write(dir.join("sprites/hot_pet.png"), png).is_ok());
    dir
}

#[test]
fn first_load_rejects_the_whole_pack_if_a_later_sprite_is_missing()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("partial");
    let mut pack: serde_json::Value = serde_json::from_str(&sample_pet_pack_json("First"))?;
    let mut second = pack["entities"][0].clone();
    second["id"] = "pet.second".into();
    second["visual"]["sheetPath"] = "sprites/missing.png".into();
    pack["entities"]
        .as_array_mut()
        .ok_or("missing entities")?
        .push(second);
    std::fs::write(dir.join("partial.pack.json"), pack.to_string())?;
    let (_, registry, warnings) = PackHotReloader::load_initial(dir.clone());
    let preview = ContentRegistry::load_preview_file(&dir.join("partial.pack.json"));
    std::fs::remove_dir_all(dir)?;
    assert!(preview.is_err_and(|e| e.contains("missing.png")));
    assert!(
        warnings.iter().any(|w| w.contains("missing.png")),
        "{warnings:?}"
    );
    assert!(registry.get_entity("pet.hot-reload-kitten").is_none());
    assert!(registry.get_entity("pet.second").is_none());
    assert!(registry.clip_by_name("hot.pet.walk").is_none());
    assert_eq!(
        registry.stats().atlases_loaded,
        ContentRegistry::with_built_ins().stats().atlases_loaded
    );
    Ok(())
}

#[test]
fn action_only_clip_rejects_smaller_sheet_and_keeps_decoded_pixels()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("action");
    let mut pack: serde_json::Value = serde_json::from_str(&sample_pet_pack_json("Action"))?;
    pack["entities"][0]["animMap"] = serde_json::json!({});
    pack["entities"][0]["behaviors"] = serde_json::json!([{
        "id": "play", "priority": 1, "when": {"kind": "always"},
        "action": {"kind": "playClipInPlace", "clip": "hot.pet.walk"}
    }]);
    std::fs::write(dir.join("action.pack.json"), pack.to_string())?;
    let (mut watcher, initial, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    let pixels = |reg: &ContentRegistry| {
        let id = reg.compiled_for("pet.hot-reload-kitten")?.sprite_sheet_id?;
        Some(Arc::clone(&reg.atlas(id)?.bgra_premul))
    };
    let before = pixels(&initial).ok_or("missing initial atlas")?;
    std::fs::write(
        dir.join("sprites/hot_pet.png"),
        seasonify_core::encode_png_rgba(16, 16, &[255; 16 * 16 * 4]),
    )?;
    let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("PNG edit missed")?;
    std::fs::remove_dir_all(dir)?;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("behaviors[0].action.clip")
                && w.contains("exceeds sprite sheet grid")),
        "{warnings:?}"
    );
    assert!(Arc::ptr_eq(
        &before,
        &pixels(&reg).ok_or("lost cached atlas")?
    ));
    Ok(())
}

#[test]
fn cross_pack_clip_overrides_cannot_break_earlier_sheets_or_create_alias_cycles()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("override");
    let mut first: serde_json::Value = serde_json::from_str(&sample_pet_pack_json("First"))?;
    first["entities"][0]["aliases"] = serde_json::json!(["pet.first"]);
    std::fs::write(dir.join("a.pack.json"), first.to_string())?;
    let path = dir.join("b.pack.json");
    let mut second = first;
    second["packId"] = "override".into();
    second["entities"] = serde_json::json!([]);
    second["animations"][0]["durationSec"] = 0.8.into();
    std::fs::write(&path, second.to_string())?;
    let (mut watcher, initial, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    let (_, accepted) = initial.clip_by_name("hot.pet.walk").ok_or("missing clip")?;
    assert_eq!(accepted.duration_sec, 0.8);

    let mut too_wide = second.clone();
    too_wide["animations"][0]["spriteFrames"][1]["col"] = 100.into();
    second["animations"][0]["events"] = serde_json::json!([{
        "timeSec": 0.01, "effect": {"kind": "spawnChild", "entity": "pet.first"}
    }]);
    for (invalid, reason) in [
        (too_wide, "exceeds sprite sheet grid"),
        (second, "unguarded spawnChild cycle"),
    ] {
        std::fs::write(&path, invalid.to_string())?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("edit missed")?;
        assert!(warnings.iter().any(|w| w.contains(reason)), "{warnings:?}");
        assert_eq!(
            reg.clip_by_name("hot.pet.walk").map(|(_, clip)| clip),
            Some(accepted)
        );
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

fn procedural_pair() -> (serde_json::Value, serde_json::Value) {
    let provider = serde_json::json!({
        "schemaVersion":3,"packId":"test.provider","names": {"en": "A", "ru": "A"},"version":"1",
        "animations":[{"id":"test.clip","durationSec":1.0,
            "boneTracks":[{"bone":"root","keyframes":[{"timeSec":0.0},{"timeSec":1.0,"offset":[2,0]}]}]}],
        "entities":[]
    });
    let consumer = serde_json::json!({
        "schemaVersion":3,"packId":"test.consumer","names": {"en": "B", "ru": "B"},"version":"1",
        "rigs":[{"id":"test.rig","defaultPalette":{"body":"#112233"},
            "bones":[{"name":"root","shapes":[{"shape":"ellipse","cx":0,"cy":0,
                "rx":4,"ry":3,"colorSlot":"body"}]}]}],
        "entities":[{"id":"test.dependent","category":"prop","names": {"en": "B", "ru": "B"},
            "visual":{"kind":"proceduralRig","rigId":"test.rig"},
            "animMap":{"idle":"test.clip"}}]
    });
    (provider, consumer)
}

#[test]
fn provider_cannot_replace_the_only_matching_bone_of_a_cross_pack_clip()
-> Result<(), Box<dyn std::error::Error>> {
    use serde_json::json;
    for (field, reference) in [
        ("animMap", json!({"idle":"test.clip"})),
        (
            "lifecycle",
            json!({"stages":[{"id":"idle","clip":"test.clip"}]}),
        ),
        (
            "behaviors",
            json!([{"id":"play","priority":1,"when":{"kind":"always"},
            "action":{"kind":"playClipInPlace","clip":"test.clip"}}]),
        ),
    ] {
        let dir = setup_hot_reload_temp_dir("bone-compatibility");
        let path = dir.join("a.pack.json");
        let (mut provider, mut consumer) = procedural_pair();
        consumer["entities"][0]["animMap"] = json!({});
        consumer["entities"][0][field] = reference;
        std::fs::write(&path, provider.to_string())?;
        std::fs::write(dir.join("b.pack.json"), consumer.to_string())?;
        let (mut watcher, initial, warnings) = PackHotReloader::load_initial(dir.clone());
        assert!(warnings.is_empty(), "{field}: {warnings:?}");
        let (_, accepted) = initial.clip_by_name("test.clip").ok_or("missing clip")?;
        let root = provider["animations"][0]["boneTracks"][0].clone();
        provider["animations"][0]["boneTracks"][0]["bone"] = "wing".into();
        std::fs::write(&path, serde_json::to_string_pretty(&provider)?)?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("missed edit")?;
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("test.clip") && w.contains("bone")),
            "{field}: {warnings:?}"
        );
        assert_eq!(
            reg.clip_by_name("test.clip").map(|(_, clip)| clip),
            Some(accepted)
        );
        assert!(reg.get_entity("test.dependent").is_some());

        provider["animations"][0]["boneTracks"]
            .as_array_mut()
            .ok_or("missing tracks")?
            .push(root);
        std::fs::write(&path, provider.to_string())?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("missed repair")?;
        std::fs::remove_dir_all(dir)?;
        assert!(warnings.is_empty(), "{field}: {warnings:?}");
        let (_, repaired) = reg.clip_by_name("test.clip").ok_or("lost clip")?;
        assert_eq!(repaired.bone_tracks.len(), 2);
        assert_eq!(repaired.bone_tracks[1].bone, "root");
    }
    Ok(())
}

#[test]
fn sprite_only_replacement_cannot_break_a_cross_pack_procedural_clip()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("procedural-clip");
    let (provider, consumer) = procedural_pair();
    let path = dir.join("a.pack.json");
    std::fs::write(&path, provider.to_string())?;
    std::fs::write(dir.join("b.pack.json"), consumer.to_string())?;
    let (mut watcher, initial, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    let (_, accepted) = initial.clip_by_name("test.clip").ok_or("missing clip")?;
    let mut replacement = provider;
    replacement["animations"][0] = serde_json::json!({"id":"test.clip","durationSec":1.0,
        "spriteFrames":[{"col":0,"row":0,"durationSec":1.0}]});
    for (file, pack_id) in [
        (dir.join("c.pack.json"), "test.override"),
        (path, "test.provider"),
    ] {
        replacement["packId"] = pack_id.into();
        std::fs::write(&file, replacement.to_string())?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("missed edit")?;
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("proceduralRig entity references sprite-only clip")),
            "{warnings:?}"
        );
        assert_eq!(
            reg.clip_by_name("test.clip").map(|(_, clip)| clip),
            Some(accepted)
        );
        assert!(reg.get_entity("test.dependent").is_some());
        std::fs::remove_file(file)?;
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

pub(super) fn write_spawn_pair(
    dir: &Path,
) -> Result<(serde_json::Value, serde_json::Value), Box<dyn std::error::Error>> {
    let (_, mut provider) = procedural_pair();
    provider["packId"] = "test.provider".into();
    provider["entities"][0]["id"] = "test.child".into();
    provider["entities"][0]["animMap"] = serde_json::json!({});
    let mut consumer: serde_json::Value = serde_json::from_str(&sample_pet_pack_json("Consumer"))?;
    consumer["animations"][0]["events"] = serde_json::json!([{
        "timeSec":0.01, "effect":{"kind":"spawnChild","entity":"test.child"}
    }]);
    std::fs::write(dir.join("provider.pack.json"), provider.to_string())?;
    std::fs::write(dir.join("z-consumer.pack.json"), consumer.to_string())?;
    Ok((provider, consumer))
}
