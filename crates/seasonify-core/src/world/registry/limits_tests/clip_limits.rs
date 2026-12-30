use super::*;

#[test]
fn clip_limits_reject_entire_merge_without_aliasing_ids() -> Result<(), String> {
    let mut reg = ContentRegistry::new_empty();
    let mut doc = sample_pack();
    doc["entities"] = json!([]);
    doc["rigs"] = json!([]);
    let clips = |start, count| {
        Value::Array(
            (start..start + count)
                .map(|i| {
                    json!({"id":format!("clip.{i}"),"durationSec":1.0,
            "spriteFrames":[{"col":0,"row":0,"durationSec":1.0}]})
                })
                .collect(),
        )
    };
    doc["animations"] = clips(0, 4097);
    assert!(
        validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
            .is_err_and(|e| e.contains("4096"))
    );
    let mut merge = |start, count| {
        doc["packId"] = json!(format!("test.clips-{start}"));
        doc["animations"] = clips(start, count);
        let (pack, _) =
            validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())?;
        reg.register_cached_pack(
            &mut CachedPack {
                pack,
                sprites: SpriteAtlasStore::new(),
            },
            Path::new("."),
        )
    };
    for start in [0, 4096, 8192, 12288] {
        merge(start, 4096)?;
    }
    merge(0, 1)?;
    assert!(merge(16383, 2).is_err_and(|e| e.contains("16384")));
    assert!(reg.clip_by_name("clip.16384").is_none());
    for i in 0..16384 {
        let (id, _) = reg
            .clip_by_name(&format!("clip.{i}"))
            .ok_or("missing clip")?;
        assert_eq!(id.0, i);
        assert_ne!(id.0, u16::MAX);
    }
    Ok(())
}

#[test]
fn aliases_cannot_shadow_canonical_ids_in_either_pack_order() -> Result<(), String> {
    let mut a = sample_pack();
    a["entities"][0]["id"] = json!("x");
    let mut b = a.clone();
    b["packId"] = json!("test.other");
    b["entities"][0]["id"] = json!("y");
    b["entities"][0]["aliases"] = json!(["x"]);
    b["entities"][0]["lifecycle"]["stages"][0]["onEnter"] =
        json!([{"kind":"dropPhysicalProp","propTag":"X"}]);
    let mut together = a.clone();
    together["entities"] = json!([a["entities"][0], b["entities"][0]]);
    let parse = |doc: &Value, known: &KnownContentIndex| {
        validator::parse_and_validate_pack_v3(&doc.to_string(), known)
    };
    let empty = KnownContentIndex::default();
    assert!(parse(&together, &empty).is_err_and(|e| e.contains("alias")));
    b["entities"][0]["lifecycle"]["stages"][0]["onEnter"] = json!([]);
    for (first, next) in [(&a, &b), (&b, &a)] {
        let (pack, _) = parse(first, &empty)?;
        assert!(parse(next, &empty.with_pack(&pack)).is_err_and(|e| e.contains("alias")));
        let mut reg = ContentRegistry::new_empty();
        let mut register = |pack| {
            reg.register_cached_pack(
                &mut CachedPack {
                    pack,
                    sprites: SpriteAtlasStore::new(),
                },
                Path::new("."),
            )
        };
        register(pack)?;
        let (second, _) = parse(next, &empty)?;
        assert!(register(second).is_err_and(|e| e.contains("alias")));
        assert_eq!(reg.entities().len(), 1);
    }
    a["entities"][0]["lifecycle"]["stages"][0]["onEnter"] =
        json!([{"kind":"spawnChild","entity":"X"}]);
    assert!(parse(&a, &empty).is_err_and(|e| e.contains("spawnChild cycle")));
    a["entities"][0]["lifecycle"]["stages"][0]["onEnter"] =
        json!([{"kind":"dropPhysicalProp","propTag":" X "}]);
    assert!(parse(&a, &empty).is_err_and(|e| e.contains("spawnChild cycle")));
    Ok(())
}

#[test]
fn cached_references_are_rechecked_before_registering_any_assets() -> Result<(), String> {
    let mut previous = KnownContentIndex::default();
    previous.entities.insert("child".into());
    previous.media.insert("cover".into());
    previous.particles.insert("dot".into());
    previous.blueprints.insert("stack".into());
    previous.clips.insert("idle".into());
    let mut registry = ContentRegistry::new_empty();
    for (field, value, missing) in [
        ("animMap", json!({"idle":"idle"}), "clip"),
        (
            "emitters",
            json!([{"particle":"dot","burst":1}]),
            "particle",
        ),
        ("blueprint", json!("stack"), "blueprint"),
        (
            "lifecycle",
            json!({"stages":[{"id":"initial"}],
            "stageRateInMedium":{"medium":"cover","minDepthDip":1,"rate":2}}),
            "surface medium",
        ),
        (
            "lifecycle",
            json!({"stages":[{"id":"initial","onEnter":[
            {"kind":"spawnChild","entity":"CHILD"}]}]}),
            "entity",
        ),
    ] {
        let mut doc = sample_pack();
        doc["entities"][0][field] = value;
        let (pack, _) = validator::parse_and_validate_pack_v3(&doc.to_string(), &previous)?;
        let mut cached = CachedPack {
            pack,
            sprites: SpriteAtlasStore::new(),
        };
        let result = registry.register_cached_pack(&mut cached, Path::new("."));
        assert!(
            result.is_err_and(|e| e.contains(&format!("unknown {missing}"))),
            "{field}"
        );
        assert!(registry.entities().is_empty() && registry.rig_index.is_empty());
    }
    Ok(())
}

#[test]
fn warning_previews_and_totals_respect_utf8_byte_boundaries() {
    let raw = "界".repeat(1024);
    assert_eq!(loader::preview(&raw), "界".repeat(21));
    let mut warnings = vec![raw; 32];
    loader::cap_pack_warnings(&mut warnings);
    assert_eq!(warnings.len(), 16);
    assert!(warnings.iter().all(|w| w.len() <= 256));
    assert!(warnings.iter().map(String::len).sum::<usize>() <= 4096);
    assert!(warnings[15].contains("17 more"));
}

#[test]
fn canonical_lookup_precedes_even_a_stale_alias() -> Result<(), String> {
    let mut doc = sample_pack();
    let mut second = doc["entities"][0].clone();
    second["id"] = json!("test.other");
    second["aliases"] = json!(["test.alternate"]);
    doc["entities"]
        .as_array_mut()
        .ok_or("missing entities")?
        .push(second);
    let (pack, _) =
        validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())?;
    let mut reg = ContentRegistry::new_empty();
    reg.register_cached_pack(
        &mut CachedPack {
            pack,
            sprites: SpriteAtlasStore::new(),
        },
        Path::new("."),
    )?;
    reg.alias_index.insert("test.first".into(), 1);
    assert_eq!(
        reg.get_entity("TEST.FIRST").ok_or("lost canonical id")?.id,
        "test.first"
    );
    assert_eq!(
        reg.get_entity("TEST.ALTERNATE").ok_or("lost alias")?.id,
        "test.other"
    );
    Ok(())
}

#[test]
fn rejects_immediate_stage_cycles_even_outside_initial_stage() -> Result<(), String> {
    let mut doc = sample_pack();
    let stages = &mut doc["entities"][0]["lifecycle"]["stages"];
    let effects = json!([{"kind":"setStage","stage":"second"},{"kind":"setStage","stage":"first"}]);
    stages[0]["onEnter"] = effects.clone();
    stages[1]["onEnter"] = effects;
    let parse = |doc: &Value| {
        validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
    };
    assert!(parse(&doc).is_err_and(|e| e.contains("onEnter") && e.contains("cycle")));
    doc["entities"][0]["lifecycle"]["stages"][0]["onEnter"] = json!([]);
    assert!(parse(&doc).is_err_and(|e| e.contains("cycle")));
    doc["entities"][0]["lifecycle"]["stages"][1]["onEnter"] =
        json!([{"kind":"setStage","stage":"first"}]);
    parse(&doc)?;
    doc["entities"][0]["lifecycle"]["stages"][0]["onEnter"] =
        json!([{"kind":"setStage","stage":"second"}]);
    assert!(parse(&doc).is_err_and(|e| e.contains("cycle")));
    Ok(())
}
