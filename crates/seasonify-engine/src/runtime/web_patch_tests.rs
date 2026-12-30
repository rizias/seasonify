#[cfg(windows)]
use std::io::{Read, Write};
#[cfg(windows)]
use std::net::{TcpListener, TcpStream};
#[cfg(windows)]
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use seasonify_core::{ContentRegistry, LocaleCatalog, PresetDefinition};

#[cfg(windows)]
use super::state::{EnginePipeBridge, SharedEngineState};
#[cfg(windows)]
use super::web_server::{WebUiContext, WebUiServer, handle_http_connection};

#[cfg(windows)]
fn http_json(
    port: u16,
    method: &str,
    path: &str,
    token: &str,
    body: Option<&str>,
) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Seasonify-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    let (head, resp_body) = resp.split_once("\r\n\r\n").unwrap_or((&resp, ""));
    let code = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    (code, resp_body.to_string())
}

#[cfg(windows)]
#[test]
fn web_ui_ping_returns_503_when_shutdown_flag_is_set() {
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-503-test".into(),
        None,
        Arc::clone(&reg),
        Vec::new(),
        &LocaleCatalog::builtin(),
    )));
    let bridge = Arc::new(EnginePipeBridge::new(Arc::clone(&state), reg));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let ctx = WebUiContext {
        port,
        token: "tok-503".into(),
        state,
        bridge,
        packs_dir: std::env::temp_dir(),
        reload_requested: Arc::new(AtomicBool::new(false)),
        shutdown: Arc::new(AtomicBool::new(true)),
    };
    let handle = std::thread::spawn(move || {
        let (mut srv_stream, _) = listener.accept().unwrap();
        handle_http_connection(&mut srv_stream, &ctx);
    });
    let (status, body) = http_json(port, "GET", "/api/ping", "tok-503", None);
    handle.join().unwrap();
    assert_eq!(status, 503);
    assert!(body.contains("\"shutdown\":true"), "{body}");
}

#[cfg(windows)]
fn patch_state_json(server: &WebUiServer, body: &serde_json::Value) -> serde_json::Value {
    let payload = body.to_string();
    let (status, resp) = http_json(
        server.port,
        "PATCH",
        "/api/state",
        &server.token,
        Some(&payload),
    );
    assert_eq!(status, 200, "{resp}");
    serde_json::from_str(&resp).unwrap()
}

#[cfg(windows)]
#[test]
fn web_ui_auto_respects_season_and_preset_switch_disables_live_weather() {
    let reg = Arc::new(ContentRegistry::with_built_ins());
    let bird_id = reg
        .catalog_summaries()
        .iter()
        .find(|item| item.category == seasonify_core::EntityCategory::Bird)
        .unwrap()
        .id
        .clone();
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        "web-ui-offline-auto-test".into(),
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

    let v1 = patch_state_json(
        &server,
        &serde_json::json!({
            "preferences": {
                "language": "system",
                "weather": {
                    "enabled": true,
                    "provider": "open-meteo",
                    "autoDetectRegion": true,
                    "countryCode": "US",
                    "city": "",
                    "openweatherApiKey": ""
                }
            },
            "scene": {
                "liveWeatherStyle": true,
                "counts": { bird_id: "auto" }
            }
        }),
    );
    assert_eq!(v1["preferences"]["weather"]["enabled"], true);
    assert_eq!(v1["preferences"]["language"], "system");
    let packs = v1["effectiveScene"]["composition"]["content"]["packs"]
        .as_array()
        .unwrap();
    assert!(!packs.is_empty());
    assert!(packs.iter().all(|p| p["ignoreSeason"] == false));

    let live_id = v1["activePresetId"].as_str().unwrap().to_string();
    let manual_id = PresetDefinition::cozy_winter().id;
    let v2 = patch_state_json(&server, &serde_json::json!({ "switchPresetId": manual_id }));
    assert_eq!(v2["preferences"]["weather"]["enabled"], false);
    assert_eq!(v2["preferences"]["language"], "system");

    let v3 = patch_state_json(&server, &serde_json::json!({ "switchPresetId": live_id }));
    server.shutdown();
    assert_eq!(v3["preferences"]["weather"]["enabled"], true);
    assert_eq!(v3["preferences"]["language"], "system");
}

#[cfg(windows)]
#[test]
fn webui_profile_dir_uses_portable_when_writable_and_falls_back_when_blocked() {
    use super::web_window::{is_dir_writable, resolve_webui_profile_dir};

    let root = std::env::temp_dir().join(format!("seasonify-profile-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let writable = root.join("portable");
    let fallback = root.join("fallback");
    assert!(is_dir_writable(&writable));
    assert_eq!(std::fs::read_dir(&writable).unwrap().count(), 0);
    assert_eq!(
        resolve_webui_profile_dir(Some(writable.clone()), fallback.clone()),
        writable
    );

    let blocked_file = root.join("not-a-dir");
    std::fs::write(&blocked_file, b"blocked").unwrap();
    assert!(!is_dir_writable(&blocked_file));
    assert_eq!(
        resolve_webui_profile_dir(Some(blocked_file), fallback.clone()),
        fallback
    );
    assert!(fallback.is_dir());
    let _ = std::fs::remove_dir_all(&root);
}
