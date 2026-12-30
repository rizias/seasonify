use super::*;
use crate::*;
use seasonify_core::{
    AppPreferences, EngineInstanceId, PresetDefinition, Revision, RuntimeStatus,
    SceneStatusResponse, StateToken,
};

#[test]
fn enum_variant_fields_serialize_in_camel_case_not_snake_case() {
    let req = RawEnvelope {
        protocol_version: PROTOCOL_VERSION,
        request_id: "req-1".into(),
        body: serde_json::to_value(IpcRequestBody::Mutate {
            expected: StateToken {
                engine_instance_id: EngineInstanceId("eng-abc".into()),
                revision: Revision(9_007_199_254_740_993),
            },
            op: Box::new(Mutation::SwitchPreset {
                preset_id: "builtin-quiet-work".into(),
            }),
        })
        .unwrap(),
    };
    let json = serde_json::to_string(&req).unwrap();
    assert!(
        json.contains("\"presetId\""),
        "must use camelCase presetId: {json}"
    );
    assert!(
        !json.contains("\"preset_id\""),
        "must not leak snake_case: {json}"
    );
    assert!(
        json.contains("9007199254740993"),
        "must preserve exact u64 > 2^53"
    );
}

#[test]
fn built_in_preset_cannot_be_overwritten_or_deleted() {
    let mut svc = StateService::with_defaults("eng-1");
    let tok = svc.snapshot().token;

    let upd = svc.handle_body(
        "r1".into(),
        IpcRequestBody::Mutate {
            expected: tok.clone(),
            op: Box::new(Mutation::UpdateUserPreset {
                preset_id: "builtin-cozy-winter".into(),
                preset: PresetDefinition::cozy_winter().spec,
            }),
        },
    );
    assert!(matches!(
        upd,
        IpcReply::Err {
            code: IpcErrorCode::ReadOnlyPreset,
            ..
        }
    ));

    let del = svc.handle_body(
        "r2".into(),
        IpcRequestBody::Mutate {
            expected: tok,
            op: Box::new(Mutation::DeleteUserPreset {
                preset_id: "builtin-cozy-winter".into(),
            }),
        },
    );
    assert!(matches!(
        del,
        IpcReply::Err {
            code: IpcErrorCode::ReadOnlyPreset,
            ..
        }
    ));

    let tok0 = svc.snapshot().token;
    let bad_weather = seasonify_core::WeatherConfig {
        latitude_micro: Some(95_000_000),
        longitude_micro: Some(49_000_000),
        country_code: " ru ".into(),
        city: " Moscow ".into(),
        ..Default::default()
    };
    let reply = svc.handle_body(
        "r-w1".into(),
        IpcRequestBody::Mutate {
            expected: tok0.clone(),
            op: Box::new(Mutation::UpdatePreferences {
                patch: PreferencesPatch {
                    weather: Some(bad_weather),
                    ..Default::default()
                },
            }),
        },
    );
    match reply {
        IpcReply::OkSnapshot { snapshot, .. } => {
            assert_eq!(snapshot.token.revision, tok0.revision);
            assert_eq!(snapshot.preferences.weather.latitude_micro, None);
            assert_eq!(snapshot.preferences.weather.longitude_micro, None);
        }
        other => panic!("expected Ok no-op, got {other:?}"),
    }
}

#[test]
fn protocol_mismatch_is_checked_before_body_deserialization() {
    let mut svc = StateService::with_defaults("eng-1");
    let future_json = br#"{"protocolVersion":99,"requestId":"req-fut","body":{"kind":"futureUnknownCommand","foo":123}}"#;
    let reply = svc.handle_raw_json(future_json);
    match reply {
        IpcReply::Err {
            code,
            latest_snapshot,
            supported_protocol,
            ..
        } => {
            assert_eq!(code, IpcErrorCode::ProtocolMismatch);
            assert_eq!(supported_protocol, PROTOCOL_VERSION);
            assert!(latest_snapshot.is_none());
        }
        other => panic!("expected ProtocolMismatch, got {other:?}"),
    }
}

#[test]
fn length_prefixed_framing_rejects_oversized_before_alloc() {
    let mut wire = Vec::new();
    write_frame(&mut wire, br#"{"ok":true}"#).unwrap();
    let decoded = read_frame(&mut Cursor::new(&wire)).unwrap();
    assert_eq!(decoded, br#"{"ok":true}"#);

    let oversized_len = ((MAX_FRAME_BYTES + 1) as u32).to_le_bytes();
    let err = read_frame(&mut Cursor::new(&oversized_len)).unwrap_err();
    assert!(matches!(err, FrameError::TooLarge(_)));
}

#[test]
fn canonical_ipc_replies_round_trip_camel_case_json() {
    let prefs = AppPreferences {
        active_preset_id: "builtin-cozy-winter".into(),
        ..AppPreferences::default()
    };
    let mut svc = StateService::try_new(
        EngineInstanceId("eng-fixture-01".into()),
        Revision(9_007_199_254_740_993),
        prefs,
        vec![
            PresetDefinition::snow_only(),
            PresetDefinition::cozy_winter(),
            PresetDefinition::quiet_work(),
            PresetDefinition::new_year(),
        ],
        "builtin-cozy-winter".into(),
    )
    .unwrap();

    svc.set_runtime_status(RuntimeStatus {
        available_locales: seasonify_core::LocaleCatalog::builtin().available_locales(),
        live_entities: 37,
        entity_capacity: 512,
        live_entities_by_pack: [("builtin-core".to_string(), 37)].into(),
        live_particles: 248,
        sim_tick_ms_p95: 9.25,
        load_level: seasonify_core::config::LoadLevel::High,
        deferred_commands: 2,
        ..Default::default()
    });
    let ok_reply = svc.handle_body("req-get-1".into(), IpcRequestBody::GetSnapshot);
    let ok_json = serde_json::to_string(&ok_reply).unwrap();
    let _: IpcReply = serde_json::from_str(&ok_json).unwrap();

    let previews_reply = svc.handle_body(
        "req-prev-1".into(),
        IpcRequestBody::GetEntityPreviews {
            entity_ids: vec![
                "eurasia.bullfinch".into(),
                "flora.spruce-tree".into(),
                "vehicle.winter-snowplow".into(),
            ],
        },
    );
    let previews_json = serde_json::to_string(&previews_reply).unwrap();
    let _: IpcReply = serde_json::from_str(&previews_json).unwrap();

    let conflict_reply = svc.handle_body(
        "req-stale-2".into(),
        IpcRequestBody::Mutate {
            expected: StateToken {
                engine_instance_id: EngineInstanceId("eng-old".into()),
                revision: Revision(1),
            },
            op: Box::new(Mutation::SwitchPreset {
                preset_id: "builtin-quiet-work".into(),
            }),
        },
    );
    let conflict_json = serde_json::to_string(&conflict_reply).unwrap();
    assert!(conflict_json.contains("\"latestSnapshot\""));
    assert!(!conflict_json.contains("\"latest_snapshot\""));

    let mismatch_reply = svc.handle_raw_json(
        br#"{"protocolVersion":99,"requestId":"req-mismatch-3","body":{"kind":"unknownV99"}}"#,
    );
    let mismatch_json = serde_json::to_string(&mismatch_reply).unwrap();
    assert!(mismatch_json.contains("protocolMismatch"));

    let mutate_req = RawEnvelope {
        protocol_version: PROTOCOL_VERSION,
        request_id: "req-switch-4".into(),
        body: serde_json::to_value(IpcRequestBody::Mutate {
            expected: svc.snapshot().token,
            op: Box::new(Mutation::SwitchPreset {
                preset_id: "builtin-quiet-work".into(),
            }),
        })
        .unwrap(),
    };
    let mutate_json = serde_json::to_string(&mutate_req).unwrap();
    assert!(mutate_json.contains("\"switchPreset\""));
}

#[test]
fn restarted_service_with_persisted_user1_never_reuses_id_and_accepts_64_cyrillic_chars() {
    let mut persisted = PresetDefinition::cozy_winter();
    persisted.id = "user-1".into();
    persisted.built_in = false;
    persisted.spec.name = "Старый пресет".into();

    let mut svc = StateService::try_new(
        EngineInstanceId("eng-restart".into()),
        Revision(10),
        AppPreferences::default(),
        vec![
            PresetDefinition::snow_only(),
            PresetDefinition::cozy_winter(),
            PresetDefinition::quiet_work(),
            PresetDefinition::new_year(),
            persisted,
        ],
        "builtin-cozy-winter".into(),
    )
    .unwrap();

    let tok = svc.snapshot().token;
    let mut cyrillic_spec = PresetDefinition::cozy_winter().spec;
    cyrillic_spec.name = "Мой очень длинный уютный зимний пресет 1".into();
    assert!(cyrillic_spec.name.len() > 64);
    assert!(cyrillic_spec.name.chars().count() <= 64);

    let reply = svc.handle_body(
        "r-cyr".into(),
        IpcRequestBody::Mutate {
            expected: tok,
            op: Box::new(Mutation::CreateUserPreset {
                preset: cyrillic_spec,
            }),
        },
    );
    match reply {
        IpcReply::OkSnapshot { snapshot, .. } => {
            assert_eq!(snapshot.preferences.active_preset_id, "user-2");
            let ids: std::collections::HashSet<&str> =
                snapshot.presets.iter().map(|p| p.id.as_str()).collect();
            assert_eq!(
                ids.len(),
                snapshot.presets.len(),
                "all preset IDs must be unique"
            );
        }
        other => panic!("expected Ok with unique user-2, got {other:?}"),
    }
}

#[test]
fn get_scene_status_round_trips_live_entity_counts_and_reasons() {
    let mut svc = StateService::try_new(
        EngineInstanceId("eng-status".into()),
        Revision(1),
        AppPreferences::default(),
        vec![
            PresetDefinition::snow_only(),
            PresetDefinition::cozy_winter(),
            PresetDefinition::quiet_work(),
            PresetDefinition::new_year(),
        ],
        "builtin-cozy-winter".into(),
    )
    .unwrap();
    svc.set_scene_status(SceneStatusResponse {
        entities: vec![seasonify_core::EntityPopulationStatus {
            entity_id: "tale.hedgehog".into(),
            pack_id: "hedgehog-tale".into(),
            requested_total: 1,
            effective_target: 1,
            live_total: 1,
            reasons: vec![],
        }],
        live_particles: 42,
        live_entities: 1,
        entity_capacity: 512,
        active_monitor_count: 2,
    });

    let req = serde_json::to_vec(&RawEnvelope {
        protocol_version: PROTOCOL_VERSION,
        request_id: "req-scene-status-1".into(),
        body: serde_json::to_value(IpcRequestBody::GetSceneStatus).unwrap(),
    })
    .unwrap();
    let reply = svc.handle_raw_json(&req);
    let wire = serde_json::to_vec(&reply).unwrap();
    let parsed: IpcReply = serde_json::from_slice(&wire).unwrap();
    match parsed {
        IpcReply::OkSceneStatus { scene_status, .. } => {
            assert_eq!(scene_status.live_entities, 1);
            assert_eq!(scene_status.live_particles, 42);
            assert_eq!(scene_status.active_monitor_count, 2);
            assert_eq!(scene_status.entities.len(), 1);
            assert_eq!(scene_status.entities[0].entity_id, "tale.hedgehog");
        }
        other => panic!("expected OkSceneStatus, got {other:?}"),
    }
}
