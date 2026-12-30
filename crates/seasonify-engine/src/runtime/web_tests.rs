use super::state::{EnginePipeBridge, SharedEngineState};
use super::web_server::{WebUiServer, generate_web_token};
use crate::config_store::FileConfigStore;
use seasonify_core::{ContentRegistry, EntityCategory, InactiveFrostMode, LocaleCatalog};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(windows)]
fn send_raw_http(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out
}

#[cfg(windows)]
#[test]
fn web_ui_rejects_missing_token_and_serves_html_with_valid_token() {
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-auth-test".into(),
        None,
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge = Arc::new(EnginePipeBridge::new(Arc::clone(&state), reg));
    let mut server = WebUiServer::try_start(
        state,
        bridge,
        std::env::temp_dir(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    let port = server.port;
    let token = server.token.clone();

    let bad_html = send_raw_http(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert!(bad_html.starts_with("HTTP/1.1 401"), "{bad_html}");

    let bad_host = send_raw_http(
        port,
        &format!("GET /?token={token} HTTP/1.1\r\nHost: evil.example:{port}\r\n\r\n"),
    );
    assert!(bad_host.starts_with("HTTP/1.1 403"), "{bad_host}");

    let ok_html = send_raw_http(
        port,
        &format!("GET /?token={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    );
    assert!(ok_html.starts_with("HTTP/1.1 200"), "unexpected status");
    assert!(ok_html.contains("Seasonify"));

    server.shutdown();
}

#[cfg(windows)]
#[test]
fn web_ui_api_state_and_patch_enables_birds_and_focus_frost() {
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let bird_id = reg
        .catalog_summaries()
        .iter()
        .find(|item| item.category == EntityCategory::Bird)
        .map(|item| item.id.clone())
        .unwrap();
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-patch-test".into(),
        None,
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge = Arc::new(EnginePipeBridge::new(Arc::clone(&state), reg));
    let mut server = WebUiServer::try_start(
        Arc::clone(&state),
        bridge,
        std::env::temp_dir(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    let port = server.port;
    let token = server.token.clone();

    let state_resp = send_raw_http(
        port,
        &format!(
            "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Seasonify-Token: {token}\r\n\r\n"
        ),
    );
    assert!(state_resp.starts_with("HTTP/1.1 200"));
    assert!(state_resp.contains(&bird_id));

    let mut counts = serde_json::Map::new();
    counts.insert(bird_id, serde_json::Value::String("auto".into()));
    let body = serde_json::json!({
        "scene": {
            "inactiveFrostMode": "inactiveMonitorsAndWindows",
            "inactiveFrostDelaySec": 12,
            "inactiveFrostOpacityPct": 70,
            "counts": counts
        }
    })
    .to_string();
    let patch_req = format!(
        "PATCH /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Seasonify-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let patch_resp = send_raw_http(port, &patch_req);
    assert!(patch_resp.starts_with("HTTP/1.1 200"), "{patch_resp}");

    let guard = state.lock().unwrap();
    let eff = guard.service.effective_scene();
    let comp = eff.composition.as_ref().unwrap();
    assert_eq!(
        comp.inactive_frost.mode,
        InactiveFrostMode::InactiveMonitorsAndWindows
    );
    assert_eq!(comp.auto_percher_total, 4);
    drop(guard);

    server.shutdown();
}

#[cfg(windows)]
fn http_json(
    port: u16,
    method: &str,
    path: &str,
    token: &str,
    body: Option<&str>,
) -> (u16, String) {
    let payload = body.unwrap_or("");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Seasonify-Token: {token}\r\n"
    );
    if body.is_some() {
        use std::fmt::Write as _;
        let _ = write!(
            req,
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        );
    }
    req.push_str("\r\n");
    req.push_str(payload);
    let raw = send_raw_http(port, &req);
    let status = raw
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let body_out = raw
        .split_once("\r\n\r\n")
        .map_or("", |(_, b)| b)
        .to_string();
    (status, body_out)
}

#[cfg(windows)]
#[test]
fn web_ui_token_uses_csprng_and_produces_unique_128bit_hex() {
    let t1 = generate_web_token().unwrap();
    let t2 = generate_web_token().unwrap();
    assert_eq!(t1.len(), 32);
    assert_eq!(t2.len(), 32);
    assert!(
        t1.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert_ne!(t1, t2);
}

#[cfg(windows)]
fn assert_api_errors_and_presets(port: u16, token: &str, reload_flag: &AtomicBool) {
    assert_eq!(http_json(port, "GET", "/api/state", "wrong", None).0, 401);
    assert_eq!(http_json(port, "GET", "/api/missing", token, None).0, 404);
    assert_eq!(
        http_json(port, "PATCH", "/api/state", token, Some("{bad")).0,
        400
    );
    let oversized = send_raw_http(
        port,
        &format!(
            "PATCH /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Seasonify-Token: {token}\r\nContent-Length: 300000\r\n\r\n"
        ),
    );
    assert!(oversized.starts_with("HTTP/1.1 413"), "{oversized}");
    assert_eq!(
        http_json(
            port,
            "POST",
            "/api/weather/key",
            token,
            Some(r#"{"apiKey":"test-owm-key-123"}"#),
        )
        .0,
        200
    );
    let (create_status, create_body) = http_json(
        port,
        "POST",
        "/api/presets",
        token,
        Some(r#"{"action":"create","name":"Winter QA"}"#),
    );
    assert_eq!(create_status, 200, "{create_body}");
    assert_eq!(
        http_json(
            port,
            "POST",
            "/api/presets",
            token,
            Some(r#"{"action":"create","name":"Winter QA"}"#),
        )
        .0,
        400
    );
    let created_json: serde_json::Value = serde_json::from_str(&create_body).unwrap();
    let created_id = created_json["activePresetId"].as_str().unwrap().to_string();
    let del_body = serde_json::json!({ "action": "delete", "presetId": created_id }).to_string();
    assert_eq!(
        http_json(port, "POST", "/api/presets", token, Some(&del_body)).0,
        200
    );
    assert_eq!(
        http_json(port, "POST", "/api/packs/reload", token, None).0,
        200
    );
    assert!(reload_flag.load(Ordering::Acquire));
    assert_eq!(
        http_json(port, "POST", "/api/weather/detect", token, None).0,
        200
    );
}

#[cfg(windows)]
fn assert_state_persisted_across_restart(
    store: FileConfigStore,
    reg: Arc<ContentRegistry>,
    bird_id: &str,
) {
    let state2 = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-full-test-2".into(),
        Some(store),
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge2 = Arc::new(EnginePipeBridge::new(Arc::clone(&state2), reg));
    let mut server2 = WebUiServer::try_start(
        state2,
        bridge2,
        std::env::temp_dir(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    let (st2, body2) = http_json(server2.port, "GET", "/api/state", &server2.token, None);
    assert_eq!(st2, 200);
    let v2: serde_json::Value = serde_json::from_str(&body2).unwrap();
    assert_eq!(v2["preferences"]["language"], "en");
    assert_eq!(
        v2["preferences"]["weather"]["openweatherApiKey"],
        "test-owm-key-123"
    );
    assert_eq!(
        v2["effectiveScene"]["composition"]["inactiveFrost"]["mode"],
        "inactiveMonitorsAndWindows"
    );
    assert!(body2.contains(bird_id));

    let (rst, rbody) = http_json(server2.port, "POST", "/api/reset", &server2.token, None);
    assert_eq!(rst, 200);
    let vr: serde_json::Value = serde_json::from_str(&rbody).unwrap();
    assert_eq!(vr["activePresetId"], "builtin-snow-only");
    server2.shutdown();
}

#[cfg(windows)]
#[test]
fn web_ui_full_api_contract_and_restart_persistence() {
    let dir = std::env::temp_dir().join(format!(
        "seasonify_web_api_persist_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let bird_id = reg
        .catalog_summaries()
        .iter()
        .find(|item| item.category == EntityCategory::Bird)
        .map(|item| item.id.clone())
        .unwrap();
    let reload_flag = Arc::new(AtomicBool::new(false));
    let store = FileConfigStore::in_dir(dir.clone());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-full-test-1".into(),
        Some(store.clone()),
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge = Arc::new(EnginePipeBridge::new(Arc::clone(&state), Arc::clone(&reg)));
    let mut server = WebUiServer::try_start(
        state,
        bridge,
        std::env::temp_dir(),
        Arc::clone(&reload_flag),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    assert_api_errors_and_presets(server.port, &server.token, &reload_flag);

    let mut counts = serde_json::Map::new();
    counts.insert(bird_id.clone(), serde_json::Value::String("auto".into()));
    let patch = serde_json::json!({
        "preferences": { "language": "en" },
        "scene": {
            "inactiveFrostMode": "inactiveMonitorsAndWindows",
            "inactiveFrostDelaySec": 12,
            "inactiveFrostOpacityPct": 70,
            "counts": counts
        }
    })
    .to_string();
    assert_eq!(
        http_json(
            server.port,
            "PATCH",
            "/api/state",
            &server.token,
            Some(&patch)
        )
        .0,
        200
    );
    server.shutdown();

    assert_state_persisted_across_restart(store, reg, &bird_id);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn web_ui_ping_returns_200_and_rejects_bad_token() {
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-ping-test".into(),
        None,
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge = Arc::new(EnginePipeBridge::new(Arc::clone(&state), reg));
    let shutdown = Arc::new(AtomicBool::new(false));
    let mut server = WebUiServer::try_start(
        state,
        bridge,
        std::env::temp_dir(),
        Arc::new(AtomicBool::new(false)),
        Arc::clone(&shutdown),
    )
    .unwrap();
    let unauth = http_json(server.port, "GET", "/api/ping", "wrong", None).0;
    assert_eq!(unauth, 401);
    let (ok_status, ok_body) = http_json(server.port, "GET", "/api/ping", &server.token, None);
    assert_eq!(ok_status, 200);
    assert!(ok_body.contains("\"ok\":true"), "{ok_body}");
    shutdown.store(true, Ordering::Release);
    server.shutdown();
}

#[cfg(windows)]
#[test]
fn web_ui_accepts_delayed_tcp_write_without_would_block_400() {
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-delayed-tcp-test".into(),
        None,
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge = Arc::new(EnginePipeBridge::new(Arc::clone(&state), reg));
    let mut server = WebUiServer::try_start(
        state,
        bridge,
        std::env::temp_dir(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    std::thread::sleep(Duration::from_millis(60));
    let req = format!(
        "GET /api/ping HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Seasonify-Token: {}\r\n\r\n",
        server.port, server.token
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    server.shutdown();
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
}

#[cfg(windows)]
#[test]
fn web_ui_serves_dynamic_third_party_locale_dictionary() {
    let dir = std::env::temp_dir().join(format!("seasonify-web-de-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("de.json"),
        r#"{"code":"de","nativeName":"Deutsch",
        "builtinPresets":{"builtin-new-year":"Neujahr"},
        "ui":{"nav.weather":"Wetter"}}"#,
    )
    .unwrap();
    let catalog = LocaleCatalog::load(&dir);
    let _ = std::fs::remove_dir_all(&dir);

    let reg = Arc::new(ContentRegistry::with_built_ins());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-locale-test".into(),
        None,
        Arc::clone(&reg),
        Vec::new(),
        &catalog,
    )));
    let bridge = Arc::new(EnginePipeBridge::new(Arc::clone(&state), reg));
    let mut server = WebUiServer::try_start(
        state,
        bridge,
        std::env::temp_dir(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    let patch = serde_json::json!({ "preferences": { "language": "de" } }).to_string();
    let (status, _) = http_json(
        server.port,
        "PATCH",
        "/api/state",
        &server.token,
        Some(&patch),
    );
    assert_eq!(status, 200);
    let (get_status, body) = http_json(server.port, "GET", "/api/state", &server.token, None);
    server.shutdown();
    assert_eq!(get_status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["resolvedLanguage"], "de");
    assert_eq!(json["localeStrings"]["nav.weather"], "Wetter");
    assert_eq!(json["localeStrings"]["nav.system"], "System");
    assert_eq!(json["builtinPresetNames"]["builtin-new-year"], "Neujahr");
    assert!(
        json["availableLocales"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["code"] == "de" && l["nativeName"] == "Deutsch")
    );
}
