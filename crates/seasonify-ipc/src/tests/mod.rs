use seasonify_core::{
    AmbientCadence, AppPreferences, ContentRegistry, EditablePreset, InactiveFrostMode,
    PresetDefinition, RuntimeStatus,
};
use std::sync::Arc;
mod budget_tests;
mod protocol_tests;

use crate::*;
use std::io::Cursor;
use std::path::PathBuf;

pub(super) fn mutate_json(
    svc: &mut StateService,
    op: &serde_json::Value,
) -> Result<IpcReply, serde_json::Error> {
    let request = serde_json::json!({
        "protocolVersion": PROTOCOL_VERSION, "requestId": "world",
        "body": {"kind":"mutate","expected":svc.snapshot().token,"op": op}
    });
    Ok(svc.handle_raw_json(&serde_json::to_vec(&request)?))
}

#[test]
fn old_preferences_and_presets_restore_world_defaults() -> Result<(), serde_json::Error> {
    let mut prefs = serde_json::to_value(AppPreferences::default())?;
    let mut scene = serde_json::to_value(PresetDefinition::cozy_winter().spec)?;
    if let Some(fields) = prefs.as_object_mut() {
        for name in [
            "maxEntities",
            "disabledPackIds",
            "exclusiveWorldPackId",
            "persistWorld",
        ] {
            fields.remove(name);
        }
    }
    if let Some(fields) = scene.as_object_mut() {
        for name in ["particleDensityPct", "entityCounts", "packToggles"] {
            fields.remove(name);
        }
    }
    assert_eq!(
        serde_json::from_value::<AppPreferences>(prefs)?,
        AppPreferences::default()
    );
    assert_eq!(
        serde_json::from_value::<EditablePreset>(scene)?,
        PresetDefinition::cozy_winter().spec
    );
    Ok(())
}

pub(super) fn service_with_external_packs(
    tag: &str,
) -> Result<StateService, Box<dyn std::error::Error>> {
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!("seasonify-9f-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for kind in ["world", "addon"] {
        std::fs::write(dir.join(format!("{kind}.pack.json")), json!({
            "schemaVersion":3, "kind":kind, "packId":format!("demo.{kind}"), "version":"1",
            "names":{"ru":"Demo","en":"Demo"}, "toggles":[{"id":format!("demo.{kind}.show"),"default":false,"names":{"ru":"Test","en":"Test"}}]
        }).to_string())?;
    }
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_dir_all(&dir)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    Ok(StateService::with_defaults_and_registry(
        "world",
        Arc::new(reg),
    ))
}

#[test]
fn oversized_toggle_lists_keep_the_pack_selector_and_a_framed_reply()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("seasonify-9f-many-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let toggles: Vec<_> = (0..128)
        .map(|i| {
            serde_json::json!({
                "id":format!("demo.show{i}"),"names":{"ru":"Toggle","en":"Toggle"},"default":false
            })
        })
        .collect();
    std::fs::write(
        dir.join("many.pack.json"),
        serde_json::json!({
            "schemaVersion":3, "packId":"demo.many", "version":"1",
            "names":{"ru":"Demo","en":"Demo"}, "toggles":toggles
        })
        .to_string(),
    )?;
    let (reg, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_dir_all(&dir)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut svc = StateService::with_defaults_and_registry("many", Arc::new(reg));
    let full = svc.handle_body(String::new(), IpcRequestBody::GetSnapshot);
    let id = "r".repeat(MAX_FRAME_BYTES - serde_json::to_vec(&full)?.len() + 4096);
    let reply = svc.handle_body(id, IpcRequestBody::GetSnapshot);
    let IpcReply::OkSnapshot { snapshot, .. } = &reply else {
        return Err("missing snapshot".into());
    };
    let pack = snapshot
        .pack_details
        .iter()
        .find(|p| p.pack_id == "demo.many")
        .ok_or("missing pack")?;
    assert!(!pack.toggles.is_empty() && pack.toggles.len() < 128);
    write_frame(&mut Vec::new(), &serde_json::to_vec(&reply)?)?;
    Ok(())
}

#[test]
fn invalid_world_preferences_do_not_mutate_settings() -> Result<(), Box<dyn std::error::Error>> {
    use serde_json::json;
    let mut svc = service_with_external_packs("invalid")?;
    let initial = svc.snapshot();
    let world = initial
        .pack_details
        .iter()
        .find(|pack| pack.pack_id == "demo.world")
        .ok_or("world")?;
    assert_eq!(world.kind, seasonify_core::PackKind::World);
    assert_eq!(world.toggles[0].id, "demo.world.show");
    assert!(!world.toggles[0].default);
    let patch = |fields: serde_json::Value| json!({"kind":"updatePreferences","patch":fields});
    for invalid in [
        json!({"maxEntities":15,"persistWorld":false}),
        json!({"maxEntities":65537}),
        json!({"maxEntities":-1}),
        json!({"maxEntities":4_294_967_296_u64}),
        json!({"disabledPackIds":["a/b"]}),
        json!({"disabledPackIds":["a","a"]}),
        json!({"disabledPackIds":(0..129).map(|i|format!("demo.{i}")).collect::<Vec<_>>()}),
        json!({"disabledPackIds":["demo.world"]}),
        json!({"disabledPackIds":["builtin-core"]}),
        json!({"exclusiveWorldPackId":"absent"}),
        json!({"inactiveFrostDelaySec":2}),
        json!({"inactiveFrostDelaySec":301}),
        json!({"inactiveFrostOpacityPct":14}),
        json!({"inactiveFrostOpacityPct":96}),
    ] {
        assert!(matches!(
            mutate_json(&mut svc, &patch(invalid))?,
            IpcReply::Err {
                code: IpcErrorCode::ValidationError,
                ..
            }
        ));
        assert_eq!(svc.snapshot(), initial);
    }
    let addon_solo = mutate_json(
        &mut svc,
        &patch(json!({
            "exclusiveWorldPackId":"demo.addon",
            "ambientCadence":"occasional",
            "inactiveFrostMode":"inactiveMonitorsAndWindows",
            "inactiveFrostDelaySec":25,
            "inactiveFrostOpacityPct":75
        })),
    )?;
    assert!(matches!(addon_solo, IpcReply::OkSnapshot { .. }));
    assert_eq!(
        svc.preferences().exclusive_world_pack_id.as_deref(),
        Some("demo.addon")
    );
    assert_eq!(
        svc.preferences().ambient_cadence,
        AmbientCadence::Occasional
    );
    assert_eq!(
        svc.preferences().inactive_frost_mode,
        InactiveFrostMode::InactiveMonitorsAndWindows
    );
    assert_eq!(svc.preferences().inactive_frost_delay_sec, 25);
    assert_eq!(svc.preferences().inactive_frost_opacity_pct, 75);
    Ok(())
}

#[test]
fn world_preferences_round_trip_and_clear_exclusivity() -> Result<(), Box<dyn std::error::Error>> {
    use serde_json::json;
    let mut svc = service_with_external_packs("patch")?;
    let patch = |fields: serde_json::Value| json!({"kind":"updatePreferences","patch":fields});
    let reply = mutate_json(
        &mut svc,
        &patch(json!({"maxEntities":65536,"disabledPackIds":["demo.addon"],
        "exclusiveWorldPackId":"demo.world","persistWorld":false})),
    )?;
    assert!(matches!(reply, IpcReply::OkSnapshot { .. }));
    assert_eq!(svc.preferences().max_entities, 65536);
    assert_eq!(svc.preferences().disabled_pack_ids, ["demo.addon"]);
    assert!(!svc.preferences().persist_world);
    mutate_json(&mut svc, &patch(json!({"maxEntities":16})))?;
    assert_eq!(svc.preferences().max_entities, 16);
    assert_eq!(
        svc.preferences().exclusive_world_pack_id.as_deref(),
        Some("demo.world")
    );
    mutate_json(
        &mut svc,
        &patch(json!({"exclusiveWorldPackId":"","persistWorld":true,"disabledPackIds":[]})),
    )?;
    assert!(svc.preferences().exclusive_world_pack_id.is_none());
    assert!(svc.preferences().persist_world && svc.preferences().disabled_pack_ids.is_empty());
    Ok(())
}

#[test]
fn invalid_world_drafts_leave_the_preview_and_token_unchanged() -> Result<(), serde_json::Error> {
    use serde_json::json;
    let mut svc = StateService::with_defaults("world");
    let before = svc.snapshot();
    for (key, value) in [
        ("particleDensityPct", json!(201)),
        ("entityCounts", json!({"demo.id":257})),
        ("entityCounts", json!({"bad key":0})),
        ("packToggles", json!({"":false})),
        (
            "entityCounts",
            json!(
                (0..129)
                    .map(|i| (format!("demo.{i}"), 2))
                    .collect::<std::collections::BTreeMap<_, _>>()
            ),
        ),
        (
            "packToggles",
            json!(
                (0..129)
                    .map(|i| (format!("demo.{i}"), true))
                    .collect::<std::collections::BTreeMap<_, _>>()
            ),
        ),
    ] {
        let mut scene = serde_json::to_value(svc.effective_scene())?;
        scene[key] = value;
        let reply = mutate_json(&mut svc, &json!({"kind":"setPreview","preview":scene}))?;
        assert!(matches!(
            reply,
            IpcReply::Err {
                code: IpcErrorCode::ValidationError,
                ..
            }
        ));
        assert_eq!(svc.snapshot(), before);
    }
    Ok(())
}

#[test]
fn get_snapshot_budgets_escaped_locale_names() -> Result<(), Box<dyn std::error::Error>> {
    let mut service = StateService::with_defaults("locales");
    service.set_runtime_status(RuntimeStatus {
        available_locales: (0..3000)
            .map(|i| seasonify_core::LocaleOption {
                code: format!("l{i}"),
                native_name: "\"\\".repeat(32),
            })
            .collect(),
        ..Default::default()
    });
    let reply = service.handle_body("locales".into(), IpcRequestBody::GetSnapshot);
    let bytes = serde_json::to_vec(&reply)?;
    assert!(bytes.len() <= MAX_FRAME_BYTES);
    let IpcReply::OkSnapshot { snapshot, .. } = reply else {
        return Err("missing snapshot".into());
    };
    assert!((1..3000).contains(&snapshot.runtime_status.available_locales.len()));
    Ok(())
}

#[test]
fn world_telemetry_and_full_override_maps_share_the_actual_wire_budget()
-> Result<(), Box<dyn std::error::Error>> {
    use seasonify_core::config::LoadLevel;
    let mut svc = StateService::with_defaults("world");
    let mut scene = svc.effective_scene();
    scene.particle_density_pct = 200;
    for i in 0..128 {
        scene
            .entity_counts
            .insert(format!("entity.{i:056}"), if i == 0 { 0 } else { 256 });
        scene
            .pack_toggles
            .insert(format!("toggle.{i:056}"), i % 2 == 0);
    }
    let mut status = RuntimeStatus {
        live_entities: 6000,
        entity_capacity: 8192,
        live_particles: 2400,
        sim_tick_ms_p95: 14.5,
        load_level: LoadLevel::Overload,
        deferred_commands: 3,
        ..Default::default()
    };
    for i in 0..6000 {
        status
            .live_entities_by_pack
            .insert(format!("pack.{i:059}"), 1);
    }
    svc.set_runtime_status(status);
    let reply = mutate_json(
        &mut svc,
        &serde_json::json!({"kind":"setPreview","preview":scene}),
    )?;
    let bytes = serde_json::to_vec(&reply)?;
    let mut wire = Vec::new();
    write_frame(&mut wire, &bytes)?;
    let round_trip: IpcReply = serde_json::from_slice(&read_frame(&mut Cursor::new(wire))?)?;
    let IpcReply::OkSnapshot { snapshot, .. } = round_trip else {
        return Err("unframeable preview".into());
    };
    assert_eq!(snapshot.active_preview, Some(scene));
    assert!(!snapshot.entity_catalog.is_empty() && !snapshot.pack_details.is_empty());
    let status = &snapshot.runtime_status;
    assert_eq!(status.sim_tick_ms_p95, 14.5);
    assert_eq!(status.deferred_commands, 3);
    assert_eq!(status.load_level, LoadLevel::Overload);
    assert!(!status.live_entities_by_pack.is_empty() && status.live_entities_by_pack.len() < 6000);
    assert!(bytes.len() <= MAX_FRAME_BYTES);
    Ok(())
}

pub(super) fn fixtures_dir() -> PathBuf {
    std::env::temp_dir().join(format!("seasonify_ipc_fixtures_{}", std::process::id()))
}

#[test]
fn oversized_pack_diagnostics_fit_snapshots_mutations_and_errors()
-> Result<(), Box<dyn std::error::Error>> {
    let dir =
        std::env::temp_dir().join(format!("seasonify-ipc-diagnostics-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let huge = "界".repeat(140 * 1024 / 3 + 1);
    let doc = serde_json::json!({"schemaVersion":3,"packId":"test.large","version":"1",
        "names":{"en":"Test","ru":"Test"},"entities":[{"id":huge,"category":"prop",
        "names":{"en":"Test","ru":"Test"},"visual":{"kind":"proceduralRig","rigId":"absent"}}]});
    std::fs::write(dir.join("bad.pack.json"), doc.to_string())?;
    let (registry, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::remove_dir_all(dir)?;
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("invalid identifier") && warnings[0].len() <= 256);
    let mut service = StateService::with_defaults_and_registry("diag", Arc::new(registry));
    let mut status = service.snapshot().runtime_status;
    status.warnings = vec![huge.clone(); 17];
    status.pack_diagnostics = [warnings, vec![huge; 16]].concat();
    service.set_runtime_status(status);
    let expected = service.snapshot().token;
    let mutation = IpcRequestBody::Mutate {
        expected,
        op: Box::new(Mutation::SetPaused { paused: true }),
    };
    for request in [IpcRequestBody::GetSnapshot, mutation.clone()] {
        let reply = service.handle_body("ok".into(), request);
        let IpcReply::OkSnapshot { snapshot, .. } = &reply else {
            return Err("missing snapshot".into());
        };
        for list in [
            &snapshot.runtime_status.warnings,
            &snapshot.runtime_status.pack_diagnostics,
        ] {
            assert!(!list.is_empty() && list.len() <= 16 && list.iter().all(|s| s.len() <= 256));
        }
        write_frame(&mut Vec::new(), &serde_json::to_vec(&reply)?)?;
    }
    assert!(service.preferences().user_paused);
    let reply = service.handle_body("\n".repeat(MAX_FRAME_BYTES / 2), mutation);
    assert!(matches!(
        reply,
        IpcReply::Err {
            code: IpcErrorCode::RevisionConflict,
            ..
        }
    ));
    write_frame(&mut Vec::new(), &serde_json::to_vec(&reply)?)?;
    Ok(())
}
