use super::*;

pub(super) fn sample_pack() -> Value {
    json!({
        "schemaVersion":3, "packId":"test.limits", "version":"1",
        "names": {"en": "Limits", "ru": "Limits"},
        "rigs":[{"id":"test.rig","defaultPalette":{"body":"#112233"},
            "bones":[{"name":"root","shapes":[{"shape":"ellipse","cx":0,"cy":0,
                "rx":4,"ry":3,"colorSlot":"body"}]}]}],
        "entities":[{"id":"test.first","category":"prop","names": {"en": "A", "ru": "A"},
            "locomotion":{"kind":"ballistic","gravityDipS2":100},
            "visual":{"kind":"proceduralRig","rigId":"test.rig"},
            "lifecycle":{"stages":[{"id":"first"},{"id":"second"}]}}]
    })
}

fn table_pack(field: &str, item: &Value, start: usize, count: usize) -> Value {
    let mut doc = sample_pack();
    doc["entities"] = json!([]);
    doc["packId"] = json!(format!("test.batch-{start}"));
    doc[field] = Value::Array(
        (start..start + count)
            .map(|i| {
                let mut row = item.clone();
                if field != "weather" {
                    row["id"] = json!(format!("test.row-{i}"));
                }
                row
            })
            .collect(),
    );
    doc
}

#[test]
fn pack_and_merged_table_limits_reject_whole_excess_batch() -> Result<(), String> {
    let sample = sample_pack();
    let named = json!({"names": {"en": "A", "ru": "A"}});
    let medium = json!({"seasons":[],"maxHeightDip":2,"growthMode":"fallingDeposit",
        "renderStyle":"smoothDrift","primaryColor":"#abcdef",
        "highlightColor":"#abcdef","shadowColor":"#abcdef"});
    for (field, item, per_pack, merged) in [
        ("toggles", named.clone(), 128, 1024),
        ("particles", json!({"shape":{"kind":"dot"}}), 256, 2048),
        ("weather", json!({"when":{}}), 128, 1024),
        ("surfaceMedia", medium, 32, 128),
        (
            "decor",
            json!({"kind":"hanger","attachTo":["windowTop"],
            "hanger":{"spacingDip":8}}),
            64,
            256,
        ),
        (
            "atmosphere",
            json!({"kind":"tint","colorHex":"#123456","alpha":0.2}),
            64,
            256,
        ),
        ("rigs", sample["rigs"][0].clone(), 256, 2048),
        ("blueprints", json!({"parts":[{"id":"base"}]}), 128, 1024),
        ("entities", sample["entities"][0].clone(), 2048, 8192),
        ("calendarOverlays", named, 64, 256),
    ] {
        let mut reg = ContentRegistry::new_empty();
        let parse = |start, count| {
            let doc = table_pack(field, &item, start, count);
            validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
                .map(|(pack, _)| pack)
        };
        assert!(
            parse(0, per_pack + 1)
                .is_err_and(|e| e.contains(field) && e.contains(&per_pack.to_string())),
            "{field} per pack"
        );
        let register = |reg: &mut ContentRegistry, pack| {
            reg.register_cached_pack(
                &mut CachedPack {
                    pack,
                    sprites: SpriteAtlasStore::new(),
                },
                Path::new("."),
            )
        };
        for start in (0..merged).step_by(per_pack) {
            register(&mut reg, parse(start, per_pack)?)?;
        }
        if !matches!(field, "weather" | "calendarOverlays") {
            register(&mut reg, parse(0, 1)?)?;
        }
        let mut excess = parse(merged, 1)?;
        excess
            .tags
            .push(serde_json::from_value(json!({"id":"overflow"})).map_err(|e| e.to_string())?);
        assert!(
            register(&mut reg, excess)
                .is_err_and(|e| e.contains(field) && e.contains(&merged.to_string())),
            "{field} merged"
        );
        assert!(reg.tags().lookup("overflow").is_none());
    }
    Ok(())
}

fn rule() -> Value {
    json!({"id":"test.rule","priority":1,"when":{"kind":"always"},"action":{"kind":"roamSurface"}})
}

#[test]
fn blueprint_accepts_up_to_256_parts_independently_of_the_pack_table() -> Result<(), String> {
    let parse = |count: usize| {
        let parts: Vec<_> = (0..count)
            .map(|i| json!({"id":format!("part-{i}")}))
            .collect();
        let mut doc = sample_pack();
        doc["blueprints"] = json!([{"id":"test.build","parts":parts}]);
        validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
    };
    for count in [1, 65, 256] {
        let (pack, _) = parse(count)?;
        assert_eq!(pack.blueprints[0].parts.len(), count);
    }
    for count in [0, 257] {
        assert!(parse(count).is_err_and(|e| e.contains("parts") && e.contains("1..=256")));
    }
    Ok(())
}

#[test]
fn nested_tables_accept_the_limit_and_reject_one_more() -> Result<(), String> {
    let mut doc = sample_pack();
    doc["particles"] = json!([{"id":"spark","shape":{"kind":"dot"}}]);
    doc["atmosphere"] = json!([{"id":"a","kind":"tint","colorHex":"#123456","alpha":0.2}]);
    doc["weather"] = json!([{"when":{}}]);
    for (parent, field, limit, row) in [
        ("/weather/0", "atmosphere", 64, json!("a")),
        ("/entities/0", "behaviors", 64, rule()),
        (
            "/entities/0",
            "emitters",
            16,
            json!({"particle":"spark","burst":1}),
        ),
        ("/entities/0", "sockets", 32, json!({"kind":"carry"})),
        ("/entities/0/lifecycle", "stages", 32, json!({})),
    ] {
        let mut case = doc.clone();
        let mut rows: Vec<_> = (0..=limit)
            .map(|i| {
                let mut item = row.clone();
                if !matches!(field, "atmosphere" | "emitters") {
                    item["id"] = json!(format!("test.item-{i}"));
                }
                item
            })
            .collect();
        let extra = rows.pop().ok_or("missing extra row")?;
        case.pointer_mut(parent).ok_or("missing owner")?[field] = json!(rows);
        if field == "behaviors" {
            case["entities"][0]["lifecycle"]["stages"][0]["behaviorsEnabled"] =
                json!(["test.item-63"]);
        }
        let parse = |doc: &Value| {
            validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
        };
        let (pack, _) = parse(&case)?;
        if field == "behaviors" {
            let mut reg = ContentRegistry::new_empty();
            reg.register_cached_pack(
                &mut CachedPack {
                    pack,
                    sprites: SpriteAtlasStore::new(),
                },
                Path::new("."),
            )?;
            let compiled = reg.compiled_for("test.first").ok_or("missing entity")?;
            assert_eq!(compiled.stages[0].behaviors_mask, 1_u64 << 63);
        }
        rows.push(extra);
        case.pointer_mut(parent).ok_or("missing owner")?[field] = json!(rows);
        assert!(
            parse(&case).is_err_and(|e| e.contains(field) && e.contains(&limit.to_string())),
            "{field}"
        );
    }
    Ok(())
}

#[test]
fn bounds_all_effect_lists_and_animation_cues() -> Result<(), String> {
    let mut doc = sample_pack();
    let entity = &mut doc["entities"][0];
    entity["behaviors"] = json!([rule()]);
    entity["health"] = json!({"max":1});
    entity["locomotion"] = json!({"kind":"projectile","speedDipS":1,"onContact":{}});
    entity["lifecycle"]["stages"][0]["next"] =
        json!([{"to":"second","when":{"kind":"timer","sec":1}}]);
    doc["animations"] = json!([{"id":"test.clip","durationSec":1,
        "spriteFrames":[{"col":0,"row":0,"durationSec":1}]}]);
    let effect = json!({"kind":"visualWaveArc"});
    let parse = |doc: &Value| {
        validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
    };
    for (parent, field) in [
        ("/entities/0/behaviors/0", "onTick"),
        ("/entities/0/behaviors/0", "onComplete"),
        ("/entities/0/behaviors/0", "onFail"),
        ("/entities/0/lifecycle/stages/0", "onEnter"),
        ("/entities/0/lifecycle/stages/0/next/0", "effects"),
        ("/entities/0/health", "onDeath"),
        ("/entities/0/locomotion/onContact", "effects"),
        ("/animations/0", "events"),
    ] {
        let mut case = doc.clone();
        let row = if field == "events" {
            json!({"timeSec":0.5,"effect":effect})
        } else {
            effect.clone()
        };
        case.pointer_mut(parent).ok_or("missing list owner")?[field] = json!(vec![row.clone(); 32]);
        parse(&case)?;
        case.pointer_mut(parent).ok_or("missing list owner")?[field] = json!(vec![row; 33]);
        assert!(
            parse(&case).is_err_and(|e| e.contains(field) && e.contains("32")),
            "{parent}/{field}"
        );
    }
    Ok(())
}

#[test]
fn ornament_rate_is_at_most_one_per_sixtieth_of_a_second() -> Result<(), String> {
    let mut doc = sample_pack();
    doc["particles"] = json!([{"id":"spark","shape":{"kind":"dot"}}]);
    doc["decor"] = json!([{"id":"wire","kind":"strand","attachTo":["screenTop"],
        "strand":{"segmentDip":10,"rope":{"widthDip":1,"colors":["#123456"]},
        "ornaments":[{"everyDip":6,"shape":{"kind":"dot"},
            "emitter":{"ratePerSec":60,"particle":"spark"}}]}}]);
    let parse = |doc: &Value| {
        validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
    };
    parse(&doc)?;
    for rate in [-0.01, 60.01, 10_000.0] {
        doc["decor"][0]["strand"]["ornaments"][0]["emitter"]["ratePerSec"] = json!(rate);
        assert!(parse(&doc).is_err_and(|e| e.contains("ratePerSec")));
    }
    Ok(())
}

#[test]
fn rejects_amplifying_seasons_and_entity_counts_before_deserialization() {
    let parse = |doc: Value| {
        validator::parse_and_validate_pack_v3(&doc.to_string(), &KnownContentIndex::default())
    };
    for seasons in [
        json!(vec!["winter"; 8192]),
        json!({"winter":1}),
        json!([42]),
        json!(["x".repeat(8192)]),
    ] {
        let doc = json!({"schemaVersion":3, "seasons":seasons, "entities":vec![json!({});2048]});
        assert!(parse(doc).is_err_and(|e| e.starts_with("seasons:")));
    }
    let doc = json!({"schemaVersion":3,"entities":vec![json!({});4097]});
    assert!(parse(doc).is_err_and(|e| e.starts_with("entities:")));
}

fn palette(len: usize) -> Value {
    Value::Object(
        (0..len)
            .map(|i| (format!("c{i}"), json!("#abcdef")))
            .collect(),
    )
}

#[test]
fn rejects_oversized_individual_and_aggregate_palettes() -> Result<(), String> {
    let mut doc = sample_pack();
    let known = KnownContentIndex::default();
    let parse = |doc: &Value| validator::parse_and_validate_pack_v3(&doc.to_string(), &known);
    parse(&doc)?;
    doc["rigs"][0]["defaultPalette"] = palette(257);
    assert!(parse(&doc).is_err_and(|e| e.contains("256 entries")));
    doc["rigs"][0]["defaultPalette"] = palette(256);
    for i in 0..15 {
        doc["rigs"][0]["paletteByTheme"][format!("theme{i}")] = palette(256);
    }
    parse(&doc)?;
    doc["entities"][0]["lifecycle"]["stages"][1]["palette"] = palette(1);
    assert!(parse(&doc).is_err_and(|e| e.contains("4096 entries")));
    Ok(())
}

#[test]
fn shared_rig_palettes_survive_empty_entity_theme_and_stage_layers() -> Result<(), String> {
    let mut doc = sample_pack();
    let mut other = doc["entities"][0].clone();
    other["id"] = json!("test.other");
    other["visual"]["paletteByTheme"] = json!({"pixelArt":{"body":"#abcdef"}});
    other["lifecycle"]["stages"][1]["palette"] = json!({"body":"#334455"});
    doc["entities"]
        .as_array_mut()
        .ok_or("missing entities")?
        .push(other);
    let pack = ContentRegistry::parse_pack_v3_json(&doc.to_string())?;
    let mut warnings = Vec::new();
    let reg = ContentRegistry::build_from_packs(vec![pack], None, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let first = &reg
        .compiled_for("test.first")
        .ok_or("missing first")?
        .appearance;
    let second = &reg
        .compiled_for("test.other")
        .ok_or("missing other")?
        .appearance;
    let base = first.resolve(0, RenderThemeId::CompactCozy);
    assert!(Arc::ptr_eq(base, first.resolve(1, RenderThemeId::PixelArt)));
    assert!(Arc::ptr_eq(
        base,
        second.resolve(0, RenderThemeId::NeutralFluent)
    ));
    assert_eq!(base["body"], crate::ColorRgba::from_u8(17, 34, 51, 255));
    assert_eq!(
        second.resolve(0, RenderThemeId::PixelArt)["body"],
        crate::ColorRgba::from_u8(171, 205, 239, 255)
    );
    assert_eq!(
        second.resolve(1, RenderThemeId::PixelArt)["body"],
        crate::ColorRgba::from_u8(51, 68, 85, 255)
    );
    Ok(())
}

#[test]
fn bounds_hanger_profile_colors_and_theme_overrides() -> Result<(), String> {
    let mut doc = sample_pack();
    let item = json!({"offsetFromRightDip":1,"lengthDip":5,"widthDip":2});
    doc["decor"] = json!([{"id":"test.hanger","kind":"hanger","attachTo":["windowTop"],
        "hanger":{"profile":vec![item.clone();64],"colors":vec!["#123456";64]}}]);
    let known = KnownContentIndex::default();
    let parse = |doc: &Value| validator::parse_and_validate_pack_v3(&doc.to_string(), &known);
    parse(&doc)?;
    for (field, values) in [
        ("profile", json!(vec![item; 65])),
        ("colors", json!(vec!["#123456"; 65])),
    ] {
        let mut bad = doc.clone();
        bad["decor"][0]["hanger"][field] = values;
        assert!(parse(&bad).is_err_and(|e| e.contains("64 entries")));
    }
    doc["decor"][0]["paletteByTheme"]["cozy"] = palette(65);
    assert!(parse(&doc).is_err_and(|e| e.contains("64 entries")));
    Ok(())
}

#[test]
fn rejects_excessive_decor_and_dense_ornaments() -> Result<(), String> {
    let mut doc = sample_pack();
    let known = KnownContentIndex::default();
    let parse = |doc: &Value| validator::parse_and_validate_pack_v3(&doc.to_string(), &known);
    let ornament = json!({"everyDip":6,"shape":{"kind":"dot"}});
    let strand = json!({"id":"test.wire","kind":"strand","attachTo":["screenTop"],
        "strand":{"segmentDip":10,"rope":{"widthDip":1,"colors":["#123456"]},
                  "ornaments":vec![ornament.clone();32]}});
    doc["decor"] = json!([strand.clone()]);
    parse(&doc)?;
    doc["decor"][0]["strand"]["ornaments"][0]["everyDip"] = json!(5.99);
    assert!(parse(&doc).is_err_and(|e| e.contains("everyDip")));
    doc["decor"][0]["strand"]["ornaments"] = json!(vec![ornament; 33]);
    assert!(parse(&doc).is_err_and(|e| e.contains("ornaments")));
    doc["decor"] = json!(vec![strand; 65]);
    assert!(parse(&doc).is_err_and(|e| e.contains("decor") && e.contains("64")));
    doc["decor"] = json!([{"id":"test.row","kind":"hanger","hanger":{"spacingDip":0.1}}]);
    assert!(parse(&doc).is_err_and(|e| e.contains("spacingDip")));
    Ok(())
}
