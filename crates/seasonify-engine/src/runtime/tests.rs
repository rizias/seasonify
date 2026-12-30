use super::state::{EnginePipeBridge, SharedEngineState};
use super::*;
use crate::config_store::FileConfigStore;
use crate::win32::pipe::PipeHandler;
use seasonify_core::ConfigStore;
use seasonify_core::{ContentRegistry, LocaleCatalog};
use seasonify_ipc::{IpcReply, IpcRequestBody, Mutation};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn rolling_tick_p95_uses_only_recorded_simulation_samples() {
    use seasonify_core::config::LoadLevel;
    let mut samples = TickSamples::new();
    assert_eq!(samples.p95(), 0.0);
    for i in 1..=20 {
        samples.record(Duration::from_millis(i));
    }
    assert_eq!(samples.p95(), 19.0);
    for _ in 0..60 {
        samples.record(Duration::from_millis(8));
    }
    assert_eq!(samples.p95(), 8.0);
    assert_eq!(LoadLevel::from_tick_ms(samples.p95()), LoadLevel::Ok);
    assert_eq!(LoadLevel::from_tick_ms(8.01), LoadLevel::High);
    assert_eq!(LoadLevel::from_tick_ms(14.0), LoadLevel::High);
    assert_eq!(LoadLevel::from_tick_ms(14.01), LoadLevel::Overload);
}

#[test]
fn frame_pacer_blocks_high_frequency_message_bursts_from_accelerating_sim_time() {
    let t0 = Instant::now();
    let target = Duration::from_micros(16_667);
    let mut pacer = FramePacer::new(t0);

    let mut total_sim_sec = 0.0_f32;
    let mut stepped = 0usize;
    for ms in 1..=100u64 {
        let now = t0 + Duration::from_millis(ms);
        if let Some(dt) = pacer.try_take_dt(now, target) {
            total_sim_sec += dt;
            stepped += 1;
        }
    }

    assert!(
        (5..=7).contains(&stepped),
        "expected 5..=7 frames in 100ms at 60Hz, got {stepped}"
    );
    assert!(
        (0.08..=0.11).contains(&total_sim_sec),
        "simulated time must match real wall clock ~0.10s, got {total_sim_sec}"
    );
}

#[test]
fn day_of_year_from_ymd_and_current_local_day_and_hour_respect_leap_years_and_bounds() {
    assert_eq!(day_of_year_from_ymd(2025, 1, 1), 1);
    assert_eq!(day_of_year_from_ymd(2025, 2, 28), 59);
    assert_eq!(day_of_year_from_ymd(2025, 3, 1), 60);
    assert_eq!(day_of_year_from_ymd(2025, 12, 31), 365);

    assert_eq!(day_of_year_from_ymd(2024, 2, 29), 60);
    assert_eq!(day_of_year_from_ymd(2024, 3, 1), 61);
    assert_eq!(day_of_year_from_ymd(2024, 12, 31), 366);
    assert_eq!(day_of_year_from_ymd(2000, 12, 31), 366);
    assert_eq!(day_of_year_from_ymd(1900, 12, 31), 365);

    let (doy, hour) = current_local_day_and_hour();
    assert!((1..=366).contains(&doy), "doy out of bounds: {doy}");
    assert!(hour <= 23, "hour out of bounds: {hour}");
}

#[cfg(windows)]
#[test]
fn persistence_failure_fits_with_the_longest_accepted_ascii_mutation_id()
-> Result<(), Box<dyn std::error::Error>> {
    use seasonify_ipc::{IpcErrorCode, MAX_FRAME_BYTES, PROTOCOL_VERSION, RawEnvelope};

    let registry = Arc::new(ContentRegistry::with_built_ins());
    let store = FileConfigStore::in_dir(std::env::current_exe()?);
    let state = SharedEngineState::new(
        "persist-error".into(),
        Some(store),
        Arc::clone(&registry),
        Vec::new(),
        &LocaleCatalog::builtin(),
    );
    let body = IpcRequestBody::Mutate {
        expected: state.service.snapshot().token,
        op: Box::new(Mutation::SetPaused { paused: true }),
    };
    let mut minimum = state
        .service
        .clone()
        .handle_body(String::new(), body.clone());
    let IpcReply::OkSnapshot { snapshot, .. } = &mut minimum else {
        return Err("mutation did not succeed".into());
    };
    snapshot.entity_catalog.clear();
    snapshot.fauna_packs.clear();
    let id_len = MAX_FRAME_BYTES - serde_json::to_vec(&minimum)?.len();
    let request = serde_json::to_vec(&RawEnvelope {
        protocol_version: PROTOCOL_VERSION,
        request_id: "r".repeat(id_len),
        body: serde_json::to_value(body)?,
    })?;
    assert!(request.len() <= MAX_FRAME_BYTES);
    let bridge = EnginePipeBridge::new(Arc::new(Mutex::new(state)), registry);
    let bytes = bridge.handle_request(1, &request);
    assert!(bytes.len() <= MAX_FRAME_BYTES);
    let IpcReply::Err {
        code,
        request_id,
        message,
        latest_snapshot,
        ..
    } = serde_json::from_slice(&bytes)?
    else {
        return Err("expected a persistence failure".into());
    };
    let state = bridge.state.lock().map_err(|_| "poisoned state")?;
    assert!(state.service.preferences().user_paused);
    assert!(!message.is_empty());
    assert!(
        state
            .last_persist_warning
            .as_ref()
            .is_some_and(|warning| warning.starts_with(&message))
    );
    assert_eq!(code, IpcErrorCode::ValidationError);
    assert_eq!(request_id.len(), id_len);
    assert!(latest_snapshot.is_none());
    seasonify_ipc::write_frame(&mut Vec::new(), &bytes)?;
    Ok(())
}

#[cfg(windows)]
#[test]
fn engine_pipe_bridge_persists_committed_mutations_out_of_lock_and_skips_previews() {
    let dir = std::env::temp_dir().join(format!(
        "seasonify_bridge_persist_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let store = FileConfigStore::in_dir(dir.clone());
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "eng-persist-test".into(),
        Some(store.clone()),
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge = EnginePipeBridge::new(Arc::clone(&state), reg);

    let snap_req = serde_json::json!({
        "protocolVersion": seasonify_ipc::PROTOCOL_VERSION,
        "requestId": "r1",
        "body": { "kind": "getSnapshot" }
    });
    let snap_bytes = bridge.handle_request(1, &serde_json::to_vec(&snap_req).unwrap());
    let IpcReply::OkSnapshot { snapshot, .. } = serde_json::from_slice(&snap_bytes).unwrap() else {
        panic!("expected OkSnapshot");
    };

    let mutate_req = serde_json::json!({
        "protocolVersion": seasonify_ipc::PROTOCOL_VERSION,
        "requestId": "r2",
        "body": {
            "kind": "mutate",
            "expected": snapshot.token,
            "op": { "kind": "setPaused", "paused": true }
        }
    });
    let reply_bytes = bridge.handle_request(1, &serde_json::to_vec(&mutate_req).unwrap());
    let IpcReply::OkSnapshot { snapshot: s2, .. } = serde_json::from_slice(&reply_bytes).unwrap()
    else {
        panic!("expected OkSnapshot after mutate");
    };
    assert!(s2.preferences.user_paused);

    let on_disk = store.load().unwrap();
    assert_eq!(on_disk.revision, s2.token.revision);
    assert!(on_disk.preferences.user_paused);

    let _ = std::fs::remove_dir_all(&dir);
}
