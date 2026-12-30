use super::tests::*;
use super::*;

#[test]
fn renamed_child_rolls_back_both_provider_and_cached_v3_consumer()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("spawn-rollback");
    let (mut provider, consumer) = write_spawn_pair(&dir)?;
    let path = dir.join("provider.pack.json");
    let consumer_path = dir.join("z-consumer.pack.json");
    let (mut watcher, initial, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    let original = initial.get_entity("test.child").ok_or("missing provider")?;
    let (_, accepted) = initial
        .clip_by_name("hot.pet.walk")
        .ok_or("missing consumer clip")?;
    provider["entities"][0]["id"] = "test.renamed-child".into();
    for (edit, consumer_edit, reason) in [
        (
            provider.to_string(),
            consumer.to_string(),
            "unknown entity 'test.child'",
        ),
        ("{".into(), "{".into(), "invalid JSON"),
    ] {
        std::fs::write(&path, edit)?;
        std::fs::write(&consumer_path, consumer_edit)?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("missed edit")?;
        assert!(warnings.iter().any(|w| w.contains(reason)), "{warnings:?}");
        assert!(watcher.last_good.contains_key(&path));
        assert_eq!(reg.get_entity("test.child"), Some(original));
        assert!(reg.get_entity("test.child").is_some());
        assert!(reg.get_entity("test.renamed-child").is_none());
        assert!(reg.get_entity("pet.hot-reload-kitten").is_some());
        assert_eq!(
            reg.clip_by_name("hot.pet.walk").map(|(_, clip)| clip),
            Some(accepted)
        );
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn moved_provider_and_repaired_consumer_commit_together() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = setup_hot_reload_temp_dir("spawn-move");
    let (mut provider, mut consumer) = write_spawn_pair(&dir)?;
    let path = dir.join("provider.pack.json");
    let consumer_path = dir.join("z-consumer.pack.json");
    let (mut watcher, initial, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    let original = initial.get_entity("test.child").ok_or("missing provider")?;
    provider["entities"][0]["id"] = "test.renamed-child".into();
    let moved = dir.join("moved.pack.json");
    std::fs::remove_file(&path)?;
    std::fs::write(&moved, provider.to_string())?;
    let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("missed move")?;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("unknown entity 'test.child'"))
    );
    assert!(watcher.last_good.contains_key(&path));
    assert_eq!(reg.get_entity("test.child"), Some(original));
    assert!(reg.get_entity("test.child").is_some());
    assert!(reg.get_entity("pet.hot-reload-kitten").is_some());
    consumer["animations"][0]["events"][0]["effect"]["entity"] = "test.renamed-child".into();
    std::fs::write(&consumer_path, consumer.to_string())?;
    let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("missed repair")?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!watcher.last_good.contains_key(&path));
    assert!(watcher.last_good.contains_key(&moved));
    assert!(reg.get_entity("test.child").is_none());
    assert!(reg.get_entity("test.renamed-child").is_some());
    assert!(reg.get_entity("pet.hot-reload-kitten").is_some());
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn cached_consumer_keeps_its_rig_and_gate_when_provider_renames_them()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("rig-gate");
    let path = dir.join("a.pack.json");
    let mut provider = serde_json::json!({
        "schemaVersion":3,"packId":"test.provider","names": {"en": "A", "ru": "A"},"version":"1",
        "rigs":[{"id":"r","defaultPalette":{"body":"#112233"},
            "bones":[{"name":"root","shapes":[{"shape":"ellipse","cx":0,"cy":0,
                "rx":4,"ry":3,"colorSlot":"body"}]}]}],
        "toggles":[{"id":"g","names": {"en": "G", "ru": "G"}}],"entities":[]
    });
    let consumer = serde_json::json!({
        "schemaVersion":3,"packId":"test.consumer","names": {"en": "B", "ru": "B"},"version":"1",
        "entities":[{"id":"test.dependent","category":"prop","names": {"en": "B", "ru": "B"},
            "gate":"g","visual":{"kind":"proceduralRig","rigId":"r"}}]
    });
    std::fs::write(&path, provider.to_string())?;
    std::fs::write(dir.join("b.pack.json"), consumer.to_string())?;
    let (mut watcher, _, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    provider["rigs"][0]["id"] = "renamed.r".into();
    provider["toggles"][0]["id"] = "renamed.g".into();
    for edit in [provider.to_string(), "{".into()] {
        std::fs::write(&path, edit)?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("missed edit")?;
        assert!(!warnings.is_empty());
        let entity = reg.compiled_for("test.dependent").ok_or("lost consumer")?;
        assert!(entity.rig_id.is_some() && entity.gate.is_some());
        assert_eq!(entity.gate, reg.toggle_id_for("g"));
        assert!(reg.toggle_id_for("renamed.g").is_none());
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn earlier_clip_edit_cannot_strand_a_cached_pack_depending_on_it()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("earlier");
    let mut consumer: serde_json::Value = serde_json::from_str(&sample_pet_pack_json("Consumer"))?;
    let mut provider = consumer.clone();
    provider["packId"] = "provider".into();
    provider["entities"] = serde_json::json!([]);
    consumer["animations"] = serde_json::json!([]);
    consumer["entities"][0]["lifecycle"] = serde_json::json!({"stages": [
        {"id": "initial"},
        {"id": "birth", "onEnter": [{"kind": "spawnChild", "entity": "pet.hot-reload-kitten"}]}
    ]});
    let path = dir.join("a.pack.json");
    std::fs::write(&path, provider.to_string())?;
    std::fs::write(dir.join("b.pack.json"), consumer.to_string())?;
    let (mut watcher, _, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");

    provider["animations"][0]["events"] = serde_json::json!([{
        "timeSec": 0.01, "effect": {"kind": "setStage", "stage": "birth"}
    }]);
    for (edit, reason) in [
        (provider.to_string(), "unguarded spawnChild cycle"),
        ("{".to_owned(), "invalid JSON"),
    ] {
        std::fs::write(&path, edit)?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("edit missed")?;
        assert!(warnings.iter().any(|w| w.contains(reason)), "{warnings:?}");
        assert!(reg.get_entity("pet.hot-reload-kitten").is_some());
        assert!(
            reg.clip_by_name("hot.pet.walk")
                .is_some_and(|(_, clip)| clip.events.is_empty())
        );
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn broken_sprite_edits_keep_the_entire_pack_and_decoded_pixels()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = setup_hot_reload_temp_dir("sprite");
    let path = dir.join("hot-reload-pet.pack.json");
    let sheet = dir.join("sprites/hot_pet.png");
    let good = sample_pet_pack_json("Original");
    std::fs::write(&path, &good)?;
    let (mut watcher, initial, warnings) = PackHotReloader::load_initial(dir.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    let atlas = |reg: &ContentRegistry| {
        let id = reg.compiled_for("pet.hot-reload-kitten")?.sprite_sheet_id?;
        Some(Arc::clone(&reg.atlas(id)?.bgra_premul))
    };
    let pixels = atlas(&initial).ok_or("missing initial atlas")?;
    let edited = sample_pet_pack_json("Replacement");
    for change in [
        edited.replace("hot_pet.png", "missing.png"),
        edited.replace(r#""col": 1"#, r#""col": 100"#),
        edited.replace(r#""entities":"#, r#""particles":[{"id":"test.spark","shape":{"kind":"sprite","sheet":"gone.png"}}],"entities":"#),
        edited.replace(r#""entities":"#, r##""surfaceMedia":[{"id":"test.cover","seasons":["winter"],"maxHeightDip":12,
            "growthMode":"fallingDeposit","renderStyle":"smoothDrift","primaryColor":"#ffffff","highlightColor":"#ffffff",
            "shadowColor":"#112233","sprite":"gone.png"}],"entities":"##),
    ] {
        std::fs::write(&path, change)?;
        let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("edit missed")?;
        assert!(warnings.iter().any(|w| w.contains("sprite")), "{warnings:?}");
        assert_eq!(reg.get_entity("pet.hot-reload-kitten").map(|e| e.names["en"].as_str()), Some("Original"));
        assert!(reg.surface_medium("test.cover").is_none());
        assert!(reg.particle_id_for("test.spark").is_none());
        assert_eq!(atlas(&reg).as_ref(), Some(&pixels));
    }
    std::fs::write(&path, edited)?;
    std::fs::write(&sheet, b"broken png")?;
    let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("PNG edit missed")?;
    assert!(!warnings.is_empty());
    assert!(Arc::ptr_eq(
        &pixels,
        &atlas(&reg).ok_or("lost cached atlas")?
    ));
    std::fs::write(
        &sheet,
        seasonify_core::encode_png_rgba(32, 16, &vec![0; 32 * 16 * 4]),
    )?;
    let (reg, warnings) = watcher.reload_packs_if_changed().ok_or("repair missed")?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        reg.get_entity("pet.hot-reload-kitten")
            .map(|e| e.names["en"].as_str()),
        Some("Replacement")
    );
    assert_ne!(atlas(&reg).as_ref(), Some(&pixels));
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn pack_hot_reloader_detects_added_modified_and_deleted_pack_json() {
    let dir = setup_hot_reload_temp_dir("lifecycle");
    let (mut reloader, initial_reg, initial_warnings) = PackHotReloader::load_initial(dir.clone());
    assert_eq!(reloader.packs_dir(), dir.as_path());
    assert!(initial_warnings.is_empty());
    assert!(initial_reg.get_entity("pet.hot-reload-kitten").is_none());
    assert!(reloader.reload_packs_if_changed().is_none());

    let pack_path = dir.join("hot-reload-pet.pack.json");
    assert!(std::fs::write(&pack_path, sample_pet_pack_json("Hot Kitten V1")).is_ok());
    let Some((reg1, warn1)) = reloader.reload_packs_if_changed() else {
        panic!("must detect newly added .pack.json");
    };
    assert!(warn1.is_empty(), "warnings: {warn1:?}");
    assert_eq!(
        reg1.get_entity("pet.hot-reload-kitten")
            .map(|e| e.names["en"].as_str()),
        Some("Hot Kitten V1")
    );
    assert!(reloader.reload_packs_if_changed().is_none());

    assert!(
        std::fs::write(
            &pack_path,
            sample_pet_pack_json("Hot Kitten Reloaded V2 Expanded"),
        )
        .is_ok()
    );
    let Some((reg2, warn2)) = reloader.reload_packs_if_changed() else {
        panic!("must detect modified .pack.json");
    };
    assert!(warn2.is_empty(), "warnings: {warn2:?}");
    assert_eq!(
        reg2.get_entity("pet.hot-reload-kitten")
            .map(|e| e.names["en"].as_str()),
        Some("Hot Kitten Reloaded V2 Expanded")
    );

    assert!(std::fs::remove_file(&pack_path).is_ok());
    let Some((reg3, _)) = reloader.reload_packs_if_changed() else {
        panic!("must detect deleted pack");
    };
    assert!(reg3.get_entity("pet.hot-reload-kitten").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pack_hot_reloader_preserves_last_known_good_pack_on_syntax_or_v3_validator_error() {
    let dir = setup_hot_reload_temp_dir("atomic");
    let pack_path = dir.join("hot-reload-pet.pack.json");
    assert!(std::fs::write(&pack_path, sample_pet_pack_json("Good V3 Kitten")).is_ok());
    let (mut reloader, initial_reg, initial_warn) = PackHotReloader::load_initial(dir.clone());
    assert!(initial_warn.is_empty());
    assert_eq!(
        initial_reg
            .get_entity("pet.hot-reload-kitten")
            .map(|e| e.names["en"].as_str()),
        Some("Good V3 Kitten")
    );

    assert!(std::fs::write(&pack_path, "{ broken json typo!").is_ok());
    let Some((reg_syntax, warn_syntax)) = reloader.reload_packs_if_changed() else {
        panic!("must detect syntax-broken edit");
    };
    assert!(!warn_syntax.is_empty());
    assert_eq!(
        reg_syntax
            .get_entity("pet.hot-reload-kitten")
            .map(|e| e.names["en"].as_str()),
        Some("Good V3 Kitten")
    );

    let bad_v3 = r#"{
        "schemaVersion": 3,
        "packId": "hot-reload-pet",
        "names": {"en": "Invalid V3", "ru": "Битый v3"},
        "version": "1.0.1",
        "entities": [{
            "id": "pet.hot-reload-kitten",
            "category": "pet",
            "names": {"en": "Broken Ref Kitten", "ru": "Кот"},
            "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
            "visual": { "kind": "proceduralRig", "rigId": "nonexistent.rig" }
        }]
    }"#;
    assert!(std::fs::write(&pack_path, bad_v3).is_ok());
    let Some((reg_v3_err, warn_v3_err)) = reloader.reload_packs_if_changed() else {
        panic!("must detect validator-rejected v3 edit");
    };
    assert!(!warn_v3_err.is_empty());
    assert_eq!(
        reg_v3_err
            .get_entity("pet.hot-reload-kitten")
            .map(|e| e.names["en"].as_str()),
        Some("Good V3 Kitten")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
