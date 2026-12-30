use std::net::TcpStream;
use std::process::Command;
use std::sync::atomic::Ordering;

use seasonify_core::AppPreferences;
use seasonify_ipc::{Mutation, PreferencesPatch};

use super::web_patch::{apply_mutation_and_persist, build_web_state_json};
use super::web_server::{WebApiKeyPayload, WebPresetAction, WebUiContext, write_json};

#[cfg(windows)]
pub(super) fn handle_api_presets(stream: &mut TcpStream, ctx: &WebUiContext, body: &[u8]) {
    let payload: WebPresetAction = match serde_json::from_slice(body) {
        Ok(p) => p,
        Err(e) => {
            write_json(
                stream,
                "400 Bad Request",
                &serde_json::json!({ "error": format!("invalid json: {e}") }),
            );
            return;
        }
    };
    let result = match payload.action.as_str() {
        "create" => {
            let Some(name) = payload
                .name
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
            else {
                write_json(
                    stream,
                    "400 Bad Request",
                    &serde_json::json!({ "error": "preset name is required" }),
                );
                return;
            };
            let mut preset = if let Ok(g) = ctx.state.lock() {
                g.service.effective_scene()
            } else {
                write_json(
                    stream,
                    "500 Internal Server Error",
                    &serde_json::json!({ "error": "state lock poisoned" }),
                );
                return;
            };
            preset.name = name;
            apply_mutation_and_persist(
                ctx,
                "web-preset-create",
                Mutation::CreateUserPreset { preset },
            )
        }
        "delete" => {
            let Some(preset_id) = payload.preset_id else {
                write_json(
                    stream,
                    "400 Bad Request",
                    &serde_json::json!({ "error": "presetId is required" }),
                );
                return;
            };
            apply_mutation_and_persist(
                ctx,
                "web-preset-delete",
                Mutation::DeleteUserPreset { preset_id },
            )
        }
        _ => Err("unknown preset action".into()),
    };
    if let Err(err) = result {
        write_json(
            stream,
            "400 Bad Request",
            &serde_json::json!({ "error": err }),
        );
        return;
    }
    write_json(stream, "200 OK", &build_web_state_json(ctx));
}

#[cfg(windows)]
pub(super) fn handle_api_reset(stream: &mut TcpStream, ctx: &WebUiContext) {
    let cur_lang = if let Ok(g) = ctx.state.lock() {
        g.service.preferences().language.clone()
    } else {
        write_json(
            stream,
            "500 Internal Server Error",
            &serde_json::json!({ "error": "state lock poisoned" }),
        );
        return;
    };
    let defaults = AppPreferences::default();
    let patch = PreferencesPatch {
        max_entities: Some(defaults.max_entities),
        disabled_pack_ids: Some(Vec::new()),
        exclusive_world_pack_id: Some(String::new()),
        ambient_cadence: Some(defaults.ambient_cadence),
        inactive_frost_mode: Some(defaults.inactive_frost_mode),
        inactive_frost_delay_sec: Some(defaults.inactive_frost_delay_sec),
        inactive_frost_opacity_pct: Some(defaults.inactive_frost_opacity_pct),
        inactive_frost_doodles: Some(defaults.inactive_frost_doodles),
        persist_world: Some(defaults.persist_world),
        monitors: Some(defaults.monitors),
        pause_on_fullscreen: Some(defaults.pause_on_fullscreen),
        exclude_from_capture: Some(defaults.exclude_from_capture),
        battery_saver: Some(defaults.battery_saver),
        autostart_hkcu: Some(defaults.autostart_hkcu),
        language: Some(cur_lang),
        weather: Some(defaults.weather),
    };
    let res = apply_mutation_and_persist(ctx, "web-reset-cancel", Mutation::CancelPreview)
        .and_then(|()| {
            apply_mutation_and_persist(
                ctx,
                "web-reset-preset",
                Mutation::SwitchPreset {
                    preset_id: "builtin-snow-only".into(),
                },
            )
        })
        .and_then(|()| {
            apply_mutation_and_persist(
                ctx,
                "web-reset-prefs",
                Mutation::UpdatePreferences { patch },
            )
        });
    if let Err(err) = res {
        write_json(
            stream,
            "400 Bad Request",
            &serde_json::json!({ "error": err }),
        );
        return;
    }
    write_json(stream, "200 OK", &build_web_state_json(ctx));
}

#[cfg(windows)]
pub(super) fn handle_api_packs_reload(stream: &mut TcpStream, ctx: &WebUiContext) {
    ctx.reload_requested.store(true, Ordering::Release);
    let (pack_count, warnings) = match ctx.state.lock() {
        Ok(g) => (
            g.service.snapshot().fauna_packs.len(),
            g.pack_warnings.clone(),
        ),
        Err(_) => (0, Vec::new()),
    };
    write_json(
        stream,
        "200 OK",
        &serde_json::json!({ "ok": true, "packCount": pack_count, "warnings": warnings }),
    );
}

#[cfg(windows)]
pub(super) fn handle_api_open_packs_folder(stream: &mut TcpStream, ctx: &WebUiContext) {
    let _ = std::fs::create_dir_all(&ctx.packs_dir);
    let _ = Command::new("explorer.exe").arg(&ctx.packs_dir).spawn();
    write_json(stream, "200 OK", &serde_json::json!({ "ok": true }));
}

#[cfg(windows)]
pub(super) fn handle_api_weather_detect(stream: &mut TcpStream, ctx: &WebUiContext) {
    let mut weather = if let Ok(g) = ctx.state.lock() {
        g.service.preferences().weather.clone()
    } else {
        write_json(
            stream,
            "500 Internal Server Error",
            &serde_json::json!({ "error": "state lock poisoned" }),
        );
        return;
    };
    weather.auto_detect_region = true;
    weather.city.clear();
    weather.latitude_micro = None;
    weather.longitude_micro = None;
    if let Err(err) = apply_mutation_and_persist(
        ctx,
        "web-weather-detect",
        Mutation::UpdatePreferences {
            patch: PreferencesPatch {
                weather: Some(weather),
                ..PreferencesPatch::default()
            },
        },
    ) {
        write_json(
            stream,
            "400 Bad Request",
            &serde_json::json!({ "error": err }),
        );
        return;
    }
    write_json(stream, "200 OK", &build_web_state_json(ctx));
}

#[cfg(windows)]
pub(super) fn handle_api_weather_key(stream: &mut TcpStream, ctx: &WebUiContext, body: &[u8]) {
    let payload: WebApiKeyPayload = match serde_json::from_slice(body) {
        Ok(p) => p,
        Err(e) => {
            write_json(
                stream,
                "400 Bad Request",
                &serde_json::json!({ "error": format!("invalid json: {e}") }),
            );
            return;
        }
    };
    let mut weather = if let Ok(g) = ctx.state.lock() {
        g.service.preferences().weather.clone()
    } else {
        write_json(
            stream,
            "500 Internal Server Error",
            &serde_json::json!({ "error": "state lock poisoned" }),
        );
        return;
    };
    weather.openweather_api_key = payload.api_key.trim().to_string();
    if let Err(err) = apply_mutation_and_persist(
        ctx,
        "web-weather-key",
        Mutation::UpdatePreferences {
            patch: PreferencesPatch {
                weather: Some(weather),
                ..PreferencesPatch::default()
            },
        },
    ) {
        write_json(
            stream,
            "400 Bad Request",
            &serde_json::json!({ "error": err }),
        );
        return;
    }
    write_json(stream, "200 OK", &build_web_state_json(ctx));
}
