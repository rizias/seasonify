use super::*;
use crate::*;
use seasonify_core::{CategorySelection, ContentRegistry, EntityCategory, PresetDefinition};
use std::sync::Arc;

#[test]
fn escaped_diagnostics_yield_to_the_actual_request_envelope()
-> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("wire");
    let mut status = service.snapshot().runtime_status;
    status.warnings = vec!["\0".repeat(256); 16];
    status.pack_diagnostics = status.warnings.clone();
    service.set_runtime_status(status);
    let base = IpcReply::OkSnapshot {
        request_id: String::new(),
        supported_protocol: PROTOCOL_VERSION,
        snapshot: service.snapshot_without_catalog(),
    };
    let room = MAX_FRAME_BYTES - serde_json::to_vec(&base)?.len();
    let reply = service.handle_body("x".repeat(room - 1600), IpcRequestBody::GetSnapshot);
    let IpcReply::OkSnapshot { snapshot, .. } = &reply else {
        return Err("missing snapshot".into());
    };
    assert_eq!(snapshot.runtime_status.warnings.len(), 1);
    assert!(snapshot.runtime_status.pack_diagnostics.is_empty());
    write_frame(&mut Vec::new(), &serde_json::to_vec(&reply)?)?;
    Ok(())
}

#[test]
fn oversized_error_envelopes_never_echo_an_unframeable_request()
-> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("errors");
    for (protocol_version, code) in [
        (0, IpcErrorCode::ProtocolMismatch),
        (PROTOCOL_VERSION, IpcErrorCode::MalformedRequest),
    ] {
        let envelope = RawEnvelope {
            protocol_version,
            request_id: "x".repeat(MAX_FRAME_BYTES - 80),
            body: serde_json::json!({}),
        };
        let bytes = serde_json::to_vec(&envelope)?;
        assert!(bytes.len() <= MAX_FRAME_BYTES);
        let reply = service.handle_raw_json(&bytes);
        assert!(matches!(&reply,IpcReply::Err{code:c,latest_snapshot:None,..} if *c == code));
        write_frame(&mut Vec::new(), &serde_json::to_vec(&reply)?)?;
    }
    Ok(())
}

#[test]
fn preview_fast_path_and_service_both_fit_large_request_ids()
-> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("previews");
    let entity = service
        .snapshot()
        .entity_catalog
        .first()
        .ok_or("missing catalog")?
        .id
        .clone();
    let request = RawEnvelope {
        protocol_version: PROTOCOL_VERSION,
        request_id: "x".repeat(MAX_FRAME_BYTES - 512),
        body: serde_json::to_value(IpcRequestBody::GetEntityPreviews {
            entity_ids: vec![entity],
        })?,
    };
    let bytes = serde_json::to_vec(&request)?;
    assert!(bytes.len() <= MAX_FRAME_BYTES);
    let fast = handle_preview_request_lockfree(&service.content_registry, &bytes)
        .ok_or("missing fast reply")?;
    assert_eq!(fast, service.handle_raw_json(&bytes));
    assert!(matches!(
        fast,
        IpcReply::Err {
            code: IpcErrorCode::ValidationError,
            ..
        }
    ));
    write_frame(&mut Vec::new(), &serde_json::to_vec(&fast)?)?;
    Ok(())
}

#[test]
fn failed_create_can_retry_with_the_original_token_and_preset_id()
-> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("create");
    let mut preset = PresetDefinition::quiet_work().spec;
    preset.name = "Atomic create".into();
    let request = IpcRequestBody::Mutate {
        expected: service.snapshot().token,
        op: Box::new(Mutation::CreateUserPreset { preset }),
    };
    let failed = service.handle_body("x".repeat(MAX_FRAME_BYTES - 4096), request.clone());
    assert!(matches!(
        failed,
        IpcReply::Err {
            code: IpcErrorCode::ValidationError,
            ..
        }
    ));
    write_frame(&mut Vec::new(), &serde_json::to_vec(&failed)?)?;
    let retry = service.handle_body("retry".into(), request);
    let IpcReply::OkSnapshot { snapshot, .. } = retry else {
        return Err("retry failed".into());
    };
    assert_eq!(snapshot.preferences.active_preset_id, "user-1");
    assert_eq!(snapshot.presets.iter().filter(|p| !p.built_in).count(), 1);
    Ok(())
}

#[test]
fn unframeable_mutation_preserves_revision_and_preferences()
-> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("atomic");
    let before = service.snapshot();
    let reply = service.handle_body(
        "x".repeat(MAX_FRAME_BYTES - 512),
        IpcRequestBody::Mutate {
            expected: before.token.clone(),
            op: Box::new(Mutation::SetPaused { paused: true }),
        },
    );
    assert!(matches!(
        reply,
        IpcReply::Err {
            code: IpcErrorCode::ValidationError,
            ..
        }
    ));
    write_frame(&mut Vec::new(), &serde_json::to_vec(&reply)?)?;
    assert_eq!(service.snapshot(), before);
    Ok(())
}

#[test]
fn oversized_snapshot_envelope_returns_a_framed_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("wire-budget");
    let request = RawEnvelope {
        protocol_version: PROTOCOL_VERSION,
        request_id: "r".repeat(MAX_FRAME_BYTES - 128),
        body: serde_json::to_value(IpcRequestBody::GetSnapshot)?,
    };
    let bytes = serde_json::to_vec(&request)?;
    assert!(bytes.len() <= MAX_FRAME_BYTES);
    let reply = service.handle_raw_json(&bytes);
    assert!(matches!(
        reply,
        IpcReply::Err {
            code: IpcErrorCode::ValidationError,
            ..
        }
    ));
    write_frame(&mut Vec::new(), &serde_json::to_vec(&reply)?)?;
    Ok(())
}

#[test]
fn snapshot_accounts_for_escaped_pack_metadata_and_preserves_builtin_catalog()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pack = serde_json::json!({
        "schemaVersion":3, "packId":"test.large", "version":"1",
        "names":{"en":"test","ru":"test"}
    });
    for field in [
        "packId",
        "names/ru",
        "names/en",
        "version",
        "author",
        "description",
    ] {
        let mut padded = pack.clone();
        padded["author"] = "".into();
        padded["description"] = "".into();
        *padded
            .pointer_mut(&format!("/{field}"))
            .ok_or("missing field")? = serde_json::json!(format!("test{}", " ".repeat(2048)));
        assert!(
            ContentRegistry::parse_pack_v3_json(&padded.to_string()).is_err(),
            "{field}"
        );
    }
    let dir = std::env::temp_dir().join(format!("seasonify-ipc-large-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    pack["version"] = serde_json::json!(" 1 ");
    pack["names"]["en"] = serde_json::json!(format!(" {} ", "\u{1}".repeat(94)));
    pack["names"]["ru"] = pack["names"]["en"].clone();
    for i in 0..32 {
        pack["packId"] = serde_json::json!(format!("test.large-{i}"));
        std::fs::write(dir.join(format!("{i}.pack.json")), pack.to_string())?;
    }
    let (registry, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_dir_all(&dir)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut service = StateService::with_defaults("wire-budget");
    let builtin = service.snapshot();
    let base =
        serde_json::to_vec(&service.handle_body(String::new(), IpcRequestBody::GetSnapshot))?.len();
    service.set_content_registry(Arc::new(registry));
    for room in [2048, 8192, 16384, 65536] {
        let id = "r".repeat(MAX_FRAME_BYTES - base - room);
        let reply = service.handle_body(id, IpcRequestBody::GetSnapshot);
        let IpcReply::OkSnapshot { snapshot, .. } = &reply else {
            return Err("snapshot failed".into());
        };
        assert_eq!(snapshot.entity_catalog, builtin.entity_catalog);
        let external: Vec<_> = snapshot
            .fauna_packs
            .iter()
            .filter(|p| !p.built_in)
            .collect();
        assert!(!external.is_empty());
        assert_eq!(external.len() == 32, room == 65536);
        assert!(
            external.iter().all(|p| p.version == "1"
                && p.names["en"].len() == 94
                && p.names["ru"].len() == 94)
        );
        let bytes = serde_json::to_vec(&reply)?;
        assert!(bytes.len() <= MAX_FRAME_BYTES);
        write_frame(&mut Vec::new(), &bytes)?;
    }
    Ok(())
}

#[test]
fn get_snapshot_trims_pack_lists_larger_than_an_entire_frame()
-> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("wire-budget");
    let builtin = service.snapshot();
    let dir = std::env::temp_dir().join(format!("seasonify-ipc-frame-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let names: std::collections::BTreeMap<_, _> = (0..20)
        .map(|i| (format!("lang-{i}"), "\u{1}".repeat(96)))
        .collect();
    for i in 0..32 {
        let pack = serde_json::json!({
            "schemaVersion": 3, "packId": format!("test.pack-{i}"),
            "version": "1", "names": names,
        });
        std::fs::write(dir.join(format!("{i}.pack.json")), pack.to_string())?;
    }
    let (registry, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_dir_all(dir)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    service.set_content_registry(Arc::new(registry));
    let packs = service.content_registry.pack_summaries();
    assert!(serde_json::to_vec(packs)?.len() > MAX_FRAME_BYTES);
    let reply = service.ok_snapshot("large".into());
    let IpcReply::OkSnapshot { snapshot, .. } = &reply else {
        return Err("snapshot failed".into());
    };
    assert_eq!(snapshot.entity_catalog, builtin.entity_catalog);
    assert!(snapshot.fauna_packs.len() < packs.len());
    assert!(snapshot.fauna_packs.len() > builtin.fauna_packs.len());
    let bytes = serde_json::to_vec(&reply)?;
    assert!(bytes.len() <= MAX_FRAME_BYTES);
    let mut wire = Vec::new();
    write_frame(&mut wire, &bytes)?;
    assert_eq!(read_frame(&mut Cursor::new(wire))?, bytes);
    Ok(())
}

#[test]
fn get_snapshot_frames_a_2048_entity_pack_within_the_catalog_budget()
-> Result<(), Box<dyn std::error::Error>> {
    use seasonify_core::world::registry::MAX_CATALOG_WIRE_BYTES;
    let entities: Vec<_> = (0..2048).map(|i| serde_json::json!({
        "id":format!("author.tree-{i}"), "category":"flora", "names":{"ru":"Дерево","en":"Tree"},
        "locomotion":{"kind":"staticAnchored"},
        "visual":{"kind":"proceduralRig","rigId":"builtin.spruce-tree"}
    })).collect();
    let pack = ContentRegistry::parse_pack_v3_json(
        &serde_json::json!({
            "schemaVersion":3, "packId":"author.trees", "version":"1",
            "names":{"en":"Trees","ru":"Trees"}, "entities":entities
        })
        .to_string(),
    )?;
    let (registry, warnings) = ContentRegistry::load_with_dir_and_extra(&fixtures_dir(), pack);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(registry.get_entity("author.tree-2047").is_some());
    let mut service = StateService::with_defaults("wire-budget");
    let builtin_count = service.snapshot().entity_catalog.len();
    service.set_content_registry(Arc::new(registry));
    let reply = service.handle_body("large".into(), IpcRequestBody::GetSnapshot);
    let IpcReply::OkSnapshot { snapshot, .. } = &reply else {
        return Err("snapshot failed".into());
    };
    assert_eq!(
        snapshot
            .entity_catalog
            .iter()
            .filter(|e| e.built_in)
            .count(),
        builtin_count
    );
    assert!(
        snapshot
            .entity_catalog
            .iter()
            .any(|e| e.id == "author.tree-0")
    );
    let catalog = serde_json::to_vec(&(&snapshot.entity_catalog, &snapshot.fauna_packs))?;
    assert!(
        catalog.len() <= MAX_CATALOG_WIRE_BYTES,
        "catalog bytes: {}",
        catalog.len()
    );
    let bytes = serde_json::to_vec(&reply)?;
    assert!(bytes.len() <= MAX_FRAME_BYTES);
    let mut wire = Vec::new();
    write_frame(&mut wire, &bytes)?;
    assert_eq!(read_frame(&mut Cursor::new(wire))?, bytes);

    let mut existing = StateService::with_defaults("saved-presets");
    let mut preset = PresetDefinition::quiet_work();
    preset.built_in = false;
    let count = 150 * 1024 / serde_json::to_vec(&preset)?.len();
    for i in 0..count {
        preset.id = format!("user-{i}");
        preset.spec.name = format!("Saved {i}");
        existing.presets.push(preset.clone());
    }
    StateService::check_snapshot_frame_budget(&existing.snapshot())?;
    existing.set_content_registry(service.content_registry);
    let reply = existing.handle_body("reloaded".into(), IpcRequestBody::GetSnapshot);
    let IpcReply::OkSnapshot {
        snapshot: after, ..
    } = &reply
    else {
        return Err("snapshot failed after reload".into());
    };
    assert_eq!(after.presets, existing.presets);
    let bytes = serde_json::to_vec(&reply)?;
    assert!(
        bytes.len() <= MAX_FRAME_BYTES,
        "reloaded frame bytes: {}",
        bytes.len()
    );
    assert!(after.entity_catalog.len() < snapshot.entity_catalog.len());
    assert_eq!(
        after.entity_catalog.iter().filter(|e| e.built_in).count(),
        builtin_count
    );
    Ok(())
}

#[test]
fn flora_selection_tracks_the_registered_layer_gate() -> Result<(), String> {
    let pack = ContentRegistry::parse_pack_v3_json(
        r#"{
        "schemaVersion": 3, "packId": "author.trees", "version": "1",
        "names":{"en":"Trees","ru":"Trees"},
        "entities": [{
            "id": "author.fir", "aliases": ["author.evergreen"], "category": "flora",
            "names":{"en":"Fir","ru":"Fir"}, "gate": "builtin.spruce-tree",
            "locomotion": {"kind": "staticAnchored"},
            "visual": {"kind": "proceduralRig", "rigId": "builtin.spruce-tree"}
        }]
    }"#,
    )?;
    let (registry, warnings) = ContentRegistry::load_with_dir_and_extra(&fixtures_dir(), pack);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut preset = PresetDefinition::new_year().spec;
    for (id, enabled) in [
        ("flora.sakura-tree", false),
        ("AUTHOR.EVERGREEN", true),
        ("author.unknown", false),
        ("FLORA.SPRUCE-TREE", true),
    ] {
        preset.category_selections.insert(
            EntityCategory::Flora,
            CategorySelection::Only {
                ids: vec![id.to_owned()],
            },
        );
        StateService::normalize_preset(&mut preset, &registry);
        assert_eq!(preset.layers.spruce_tree, enabled, "{id}");
    }
    Ok(())
}
