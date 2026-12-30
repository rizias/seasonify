use std::collections::BTreeMap;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use seasonify_core::{
    AmbientCadence, HolidayPolicy, InactiveFrostMode, PrecipitationMode, SolarRhythmMode,
    WeatherStyle,
};
use seasonify_ipc::PreferencesPatch;
use serde::Deserialize;

use super::state::{EnginePipeBridge, SharedEngineState};
use super::web_api::{
    handle_api_open_packs_folder, handle_api_packs_reload, handle_api_presets, handle_api_reset,
    handle_api_weather_detect, handle_api_weather_key,
};
pub(super) use super::web_http::write_json;
use super::web_http::{
    HttpRequest, is_allowed_host, query_param, read_http_request, write_http_response,
};
use super::web_patch::{build_web_state_json, handle_api_patch_state};

#[cfg(windows)]
const STATIC_ASSETS: &[(&str, &str, &[u8])] = &[
    (
        "/",
        "text/html; charset=utf-8",
        include_bytes!("../../../../assets/ui/index.html"),
    ),
    (
        "/index.html",
        "text/html; charset=utf-8",
        include_bytes!("../../../../assets/ui/index.html"),
    ),
    (
        "/styles.css",
        "text/css; charset=utf-8",
        include_bytes!("../../../../assets/ui/styles.css"),
    ),
    (
        "/views.css",
        "text/css; charset=utf-8",
        include_bytes!("../../../../assets/ui/views.css"),
    ),
    (
        "/state.js",
        "application/javascript; charset=utf-8",
        include_bytes!("../../../../assets/ui/state.js"),
    ),
    (
        "/views.js",
        "application/javascript; charset=utf-8",
        include_bytes!("../../../../assets/ui/views.js"),
    ),
    (
        "/focus_canvas.js",
        "application/javascript; charset=utf-8",
        include_bytes!("../../../../assets/ui/focus_canvas.js"),
    ),
    (
        "/weather_canvas.js",
        "application/javascript; charset=utf-8",
        include_bytes!("../../../../assets/ui/weather_canvas.js"),
    ),
    (
        "/events.js",
        "application/javascript; charset=utf-8",
        include_bytes!("../../../../assets/ui/events.js"),
    ),
    (
        "/bridge.js",
        "application/javascript; charset=utf-8",
        include_bytes!("../../../../assets/ui/bridge.js"),
    ),
];
#[cfg(windows)]
const SETTINGS_FAVICON_ICO: &[u8] = include_bytes!("../../../../assets/icons/seasonify.ico");

#[cfg(windows)]
pub(super) struct WebUiServer {
    pub(super) port: u16,
    pub(super) token: String,
    pub(super) shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

#[cfg(windows)]
pub(super) struct WebUiContext {
    pub(super) port: u16,
    pub(super) token: String,
    pub(super) state: Arc<Mutex<SharedEngineState>>,
    pub(super) bridge: Arc<EnginePipeBridge>,
    pub(super) packs_dir: PathBuf,
    pub(super) reload_requested: Arc<AtomicBool>,
    pub(super) shutdown: Arc<AtomicBool>,
}

#[cfg(windows)]
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WebPatchPayload {
    pub(super) paused: Option<bool>,
    pub(super) switch_preset_id: Option<String>,
    pub(super) preferences: Option<PreferencesPatch>,
    pub(super) scene: Option<WebScenePatch>,
}

#[cfg(windows)]
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WebScenePatch {
    pub(super) precipitation: Option<PrecipitationMode>,
    pub(super) weather_style: Option<WeatherStyle>,
    pub(super) intensity_pct: Option<u8>,
    pub(super) solar_rhythm: Option<SolarRhythmMode>,
    pub(super) drift_height_px: Option<u8>,
    pub(super) window_accumulation: Option<bool>,
    pub(super) taskbar_accumulation: Option<bool>,
    pub(super) slab_sliding: Option<bool>,
    pub(super) cursor_snow_brush: Option<bool>,
    pub(super) icicles_and_shards: Option<bool>,
    pub(super) icicle_drips: Option<bool>,
    pub(super) corner_frost: Option<bool>,
    pub(super) storm_cloud: Option<bool>,
    pub(super) post_rain_rainbow: Option<bool>,
    pub(super) holiday_garlands: Option<bool>,
    pub(super) spruce_tree: Option<bool>,
    pub(super) holiday_policy: Option<HolidayPolicy>,
    pub(super) inactive_frost_mode: Option<InactiveFrostMode>,
    pub(super) inactive_frost_delay_sec: Option<u16>,
    pub(super) inactive_frost_opacity_pct: Option<u8>,
    pub(super) creature_scale_pct: Option<u16>,
    pub(super) ambient_cadence: Option<AmbientCadence>,
    pub(super) live_weather_style: Option<bool>,
    pub(super) counts: Option<BTreeMap<String, serde_json::Value>>,
}

#[cfg(windows)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WebPresetAction {
    pub(super) action: String,
    pub(super) name: Option<String>,
    pub(super) preset_id: Option<String>,
}

#[cfg(windows)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WebApiKeyPayload {
    pub(super) api_key: String,
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(super) fn generate_web_token() -> Result<String, String> {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    #[link(name = "bcrypt")]
    // SAFETY: `BCryptGenRandom` is a standard Windows CNG export in `bcrypt.dll`.
    unsafe extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut core::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    let mut bytes = [0u8; 16];
    // SAFETY: `bytes` is a writable 16-byte stack buffer; null handle with `BCRYPT_USE_SYSTEM_PREFERRED_RNG` uses the OS CSPRNG.
    let status = unsafe {
        BCryptGenRandom(
            core::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(format!("BCryptGenRandom failed with NTSTATUS {status:#x}"));
    }
    let mut hex = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

#[cfg(windows)]
impl WebUiServer {
    pub(super) fn try_start(
        state: Arc<Mutex<SharedEngineState>>,
        bridge: Arc<EnginePipeBridge>,
        packs_dir: PathBuf,
        reload_requested: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("web UI loopback bind failed: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("web UI nonblocking setup failed: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("web UI local_addr failed: {e}"))?
            .port();
        let token = generate_web_token()?;
        let ctx = WebUiContext {
            port,
            token: token.clone(),
            state,
            bridge,
            packs_dir,
            reload_requested,
            shutdown: Arc::clone(&shutdown),
        };
        let stop_flag = Arc::clone(&shutdown);
        let handle = std::thread::Builder::new()
            .name("seasonify-web-ui".into())
            .spawn(move || run_web_ui_loop(&listener, &ctx, &stop_flag))
            .map_err(|e| format!("web UI thread spawn failed: {e}"))?;
        Ok(Self {
            port,
            token,
            shutdown,
            handle: Some(handle),
        })
    }

    pub(super) fn ui_url(&self) -> String {
        format!("http://127.0.0.1:{}/?token={}", self.port, self.token)
    }

    pub(super) fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(windows)]
fn run_web_ui_loop(listener: &TcpListener, ctx: &WebUiContext, shutdown: &AtomicBool) {
    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                handle_http_connection(&mut stream, ctx);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

#[cfg(windows)]
pub(super) fn handle_http_connection(stream: &mut TcpStream, ctx: &WebUiContext) {
    let req = match read_http_request(stream) {
        Ok(r) => r,
        Err((status, msg)) => {
            write_json(stream, status, &serde_json::json!({ "error": msg }));
            return;
        }
    };
    if !is_allowed_host(&req.host, ctx.port) {
        write_json(
            stream,
            "403 Forbidden",
            &serde_json::json!({ "error": "invalid host header" }),
        );
        return;
    }
    if req.method == "GET" && req.path == "/favicon.ico" {
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/x-icon\r\nCache-Control: public, max-age=3600\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            SETTINGS_FAVICON_ICO.len()
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(SETTINGS_FAVICON_ICO);
        let _ = stream.flush();
        return;
    }
    if req.method == "GET"
        && let Some((_, content_type, bytes)) = STATIC_ASSETS
            .iter()
            .find(|(route, _, _)| *route == req.path.as_str())
    {
        if (req.path == "/" || req.path == "/index.html")
            && query_param(&req.query, "token") != Some(ctx.token.as_str())
        {
            write_json(
                stream,
                "401 Unauthorized",
                &serde_json::json!({ "error": "missing or invalid token" }),
            );
            return;
        }
        write_http_response(stream, "200 OK", content_type, bytes);
        return;
    }
    if !req.path.starts_with("/api/") {
        write_json(
            stream,
            "404 Not Found",
            &serde_json::json!({ "error": "not found" }),
        );
        return;
    }
    if req.token_header != ctx.token {
        write_json(
            stream,
            "401 Unauthorized",
            &serde_json::json!({ "error": "missing or invalid token" }),
        );
        return;
    }
    route_api_request(stream, ctx, &req);
}

#[cfg(windows)]
fn route_api_request(stream: &mut TcpStream, ctx: &WebUiContext, req: &HttpRequest) {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/ping") => {
            if ctx.shutdown.load(Ordering::Acquire) {
                write_json(
                    stream,
                    "503 Service Unavailable",
                    &serde_json::json!({ "ok": false, "shutdown": true }),
                );
            } else {
                write_json(stream, "200 OK", &serde_json::json!({ "ok": true }));
            }
        }
        ("GET", "/api/state") => {
            write_json(stream, "200 OK", &build_web_state_json(ctx));
        }
        ("PATCH", "/api/state") => handle_api_patch_state(stream, ctx, &req.body),
        ("POST", "/api/presets") => handle_api_presets(stream, ctx, &req.body),
        ("POST", "/api/reset") => handle_api_reset(stream, ctx),
        ("POST", "/api/packs/reload") => handle_api_packs_reload(stream, ctx),
        ("POST", "/api/packs/open-folder") => handle_api_open_packs_folder(stream, ctx),
        ("POST", "/api/weather/detect") => handle_api_weather_detect(stream, ctx),
        ("POST", "/api/weather/key") => handle_api_weather_key(stream, ctx, &req.body),
        _ => write_json(
            stream,
            "404 Not Found",
            &serde_json::json!({ "error": "unknown endpoint" }),
        ),
    }
}
