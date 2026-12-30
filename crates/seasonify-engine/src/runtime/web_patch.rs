use std::collections::BTreeMap;
use std::net::TcpStream;
use std::sync::Arc;

use seasonify_core::{
    AmbientCadence, ContentRegistry, ContentSelection, EditablePreset, EntityCategory,
    InactiveFrostConfig, PackSelection, PopulationRule, PrecipitationMode, SceneComposition,
    StyleSource, WeatherSource, WeatherStyle,
};
use seasonify_ipc::{IpcReply, IpcRequestBody, Mutation};

use super::web_server::{WebPatchPayload, WebScenePatch, WebUiContext, write_json};

#[cfg(windows)]
pub(super) fn build_web_state_json(ctx: &WebUiContext) -> serde_json::Value {
    let reg = ctx
        .bridge
        .content_registry
        .read()
        .ok()
        .map(|g| Arc::clone(&*g));
    let (
        snapshot,
        effective_scene,
        scene_status,
        pack_warnings,
        resolved_lang,
        locale_strings,
        builtin_preset_names,
        available_locales,
    ) = match ctx.state.lock() {
        Ok(g) => {
            let snap = g.service.snapshot();
            let lang = g
                .locales
                .resolve(
                    &snap.preferences.language,
                    &snap.runtime_status.detected_locale,
                )
                .to_owned();
            let ui = g.locales.ui_strings(&lang);
            let presets_map = g.locales.builtin_preset_names(&lang);
            let avail = g.locales.available_locales();
            (
                snap,
                g.service.effective_scene(),
                g.service.scene_status().clone(),
                g.pack_warnings.clone(),
                lang,
                ui,
                presets_map,
                avail,
            )
        }
        Err(_) => return serde_json::json!({ "error": "state lock poisoned" }),
    };
    let catalog = reg.as_deref().map_or(
        snapshot.entity_catalog.as_slice(),
        ContentRegistry::catalog_summaries,
    );
    let fauna_packs = reg.as_deref().map_or(
        snapshot.fauna_packs.as_slice(),
        ContentRegistry::pack_summaries,
    );
    serde_json::json!({
        "appVersion": env!("CARGO_PKG_VERSION"),
        "activePresetId": snapshot.preferences.active_preset_id,
        "hasActivePreview": snapshot.active_preview.is_some(),
        "preferences": snapshot.preferences,
        "presets": snapshot.presets,
        "effectiveScene": effective_scene,
        "runtimeStatus": snapshot.runtime_status,
        "sceneStatus": scene_status,
        "entityCatalog": catalog,
        "faunaPacks": fauna_packs,
        "packDetails": snapshot.pack_details,
        "packsDir": ctx.packs_dir.to_string_lossy(),
        "packWarnings": pack_warnings,
        "resolvedLanguage": resolved_lang,
        "localeStrings": locale_strings,
        "builtinPresetNames": builtin_preset_names,
        "availableLocales": available_locales,
    })
}

#[cfg(windows)]
pub(super) fn apply_mutation_and_persist(
    ctx: &WebUiContext,
    req_id: &str,
    op: Mutation,
) -> Result<(), String> {
    let (reply, pending) = {
        let mut g = ctx
            .state
            .lock()
            .map_err(|_| "engine state lock poisoned".to_string())?;
        let expected = g.service.snapshot().token;
        let reply = g.service.handle_body(
            req_id.to_string(),
            IpcRequestBody::Mutate {
                expected,
                op: Box::new(op),
            },
        );
        let pending = if matches!(reply, IpcReply::OkSnapshot { .. }) {
            g.extract_pending_persist()
        } else {
            None
        };
        (reply, pending)
    };
    if let IpcReply::Err { message, .. } = reply {
        return Err(message);
    }
    if let Some(task) = pending {
        ctx.bridge.persist_outside_lock(task)?;
    }
    Ok(())
}

#[cfg(windows)]
fn apply_layer_patch(layers: &mut seasonify_core::SceneLayers, patch: &WebScenePatch) {
    if let Some(v) = patch.window_accumulation {
        layers.window_accumulation = v;
    }
    if let Some(v) = patch.taskbar_accumulation {
        layers.taskbar_accumulation = v;
    }
    if let Some(v) = patch.slab_sliding {
        layers.slab_sliding = v;
    }
    if let Some(v) = patch.cursor_snow_brush {
        layers.cursor_snow_brush = v;
    }
    if let Some(v) = patch.icicles_and_shards {
        layers.icicles_and_shards = v;
    }
    if let Some(v) = patch.icicle_drips {
        layers.icicle_drips = v;
    }
    if let Some(v) = patch.corner_frost {
        layers.corner_frost = v;
    }
    if let Some(v) = patch.storm_cloud {
        layers.storm_cloud = v;
        layers.soft_lightning = v;
    }
    if let Some(v) = patch.post_rain_rainbow {
        layers.post_rain_rainbow = v;
    }
    if let Some(v) = patch.holiday_garlands {
        layers.holiday_garlands = v;
    }
    if let Some(v) = patch.spruce_tree {
        layers.spruce_tree = v;
    }
}

#[cfg(windows)]
fn build_composed_scene_from_patch(
    base: &EditablePreset,
    patch: &WebScenePatch,
    registry: &ContentRegistry,
) -> EditablePreset {
    let mut next = base.clone();
    if let Some(p) = patch.precipitation {
        next.precipitation = p;
    }
    if let Some(ws) = patch.weather_style {
        next.weather_style = ws;
    }
    if let Some(i) = patch.intensity_pct {
        next.intensity_pct = i.min(100);
    }
    if let Some(sr) = patch.solar_rhythm {
        next.solar_rhythm = sr;
    }
    if let Some(dh) = patch.drift_height_px {
        next.drift_height_px = dh.clamp(4, 16);
    }
    if let Some(hp) = patch.holiday_policy {
        next.holiday_policy = hp;
    }
    if let Some(sc) = patch.creature_scale_pct {
        next.creature_scale_pct = sc.clamp(80, 160);
    }
    apply_layer_patch(&mut next.layers, patch);
    next.layers.blizzard_wind = next.weather_style == WeatherStyle::Blizzard;
    sync_climate_for_web_patch(&mut next, patch);
    apply_composition_patch(&mut next, patch, registry);
    next
}

#[cfg(windows)]
fn sync_climate_for_web_patch(next: &mut EditablePreset, patch: &WebScenePatch) {
    if patch.live_weather_style == Some(true) {
        next.climate_mode = seasonify_core::ClimateMode::LiveWeather;
        return;
    }
    if let Some(precip) = patch.precipitation {
        next.climate_mode = match precip {
            PrecipitationMode::Snow => seasonify_core::ClimateMode::Fixed {
                season: seasonify_core::SeasonId::Winter,
            },
            PrecipitationMode::Rain => seasonify_core::ClimateMode::Fixed {
                season: seasonify_core::SeasonId::Summer,
            },
            PrecipitationMode::Leaves => seasonify_core::ClimateMode::Fixed {
                season: seasonify_core::SeasonId::Autumn,
            },
            PrecipitationMode::Off => next.climate_mode,
            PrecipitationMode::Auto => seasonify_core::ClimateMode::LiveWeather,
        };
    }
}

#[cfg(windows)]
fn apply_composition_patch(
    next: &mut EditablePreset,
    patch: &WebScenePatch,
    registry: &ContentRegistry,
) {
    let mut comp = next.composition.clone().unwrap_or(SceneComposition {
        content: ContentSelection::Mix { packs: Vec::new() },
        weather_source: WeatherSource::BuiltIn,
        style_source: StyleSource::Manual,
        auto_percher_total: 0,
        ambient_cadence: AmbientCadence::Always,
        inactive_frost: InactiveFrostConfig::default(),
        include_builtin_decor: false,
    });
    if let Some(mode) = patch.inactive_frost_mode {
        comp.inactive_frost.mode = mode;
    }
    if let Some(delay) = patch.inactive_frost_delay_sec {
        comp.inactive_frost.delay_sec = delay.clamp(3, 300);
    }
    if let Some(op) = patch.inactive_frost_opacity_pct {
        comp.inactive_frost.opacity_pct = op.clamp(15, 95);
    }
    comp.inactive_frost.doodles_enabled = false;
    comp.include_builtin_decor = next.layers.icicles_and_shards
        || next.layers.icicle_drips
        || next.layers.holiday_garlands
        || next.layers.corner_frost;
    if let Some(cadence) = patch.ambient_cadence {
        comp.ambient_cadence = cadence;
    }
    if let Some(live) = patch.live_weather_style {
        comp.style_source = if live {
            StyleSource::Live
        } else {
            StyleSource::Manual
        };
    }
    if let Some(counts) = &patch.counts {
        let (packs, auto_birds) = build_mix_packs_from_counts(counts, registry);
        comp.content = ContentSelection::Mix { packs };
        comp.auto_percher_total = if auto_birds { 4 } else { 0 };
        comp.weather_source = if next.precipitation == PrecipitationMode::Off {
            WeatherSource::None
        } else {
            WeatherSource::BuiltIn
        };
    }
    next.composition = Some(comp);
}

#[cfg(windows)]
fn build_mix_packs_from_counts(
    counts: &BTreeMap<String, serde_json::Value>,
    registry: &ContentRegistry,
) -> (Vec<PackSelection>, bool) {
    let mut by_pack: BTreeMap<String, BTreeMap<String, PopulationRule>> = BTreeMap::new();
    let mut auto_birds = false;
    for (entity_id, val) in counts {
        let rule = parse_population_rule(val);
        if matches!(rule, PopulationRule::Off) {
            continue;
        }
        let Some(summary) = registry
            .catalog_summaries()
            .iter()
            .find(|item| item.id == *entity_id)
        else {
            continue;
        };
        if matches!(rule, PopulationRule::Auto) && summary.category == EntityCategory::Bird {
            auto_birds = true;
        }
        by_pack
            .entry(summary.pack_id.clone())
            .or_default()
            .insert(entity_id.clone(), rule);
    }
    let packs = by_pack
        .into_iter()
        .map(|(pack_id, entities)| PackSelection {
            pack_id,
            default_population: PopulationRule::Off,
            entities,
            ignore_season: false,
        })
        .collect();
    (packs, auto_birds)
}

#[cfg(windows)]
fn parse_population_rule(val: &serde_json::Value) -> PopulationRule {
    if val.as_str() == Some("auto") {
        PopulationRule::Auto
    } else if let Some(n) = val.as_u64() {
        let count = n.min(u64::from(seasonify_core::MAX_MANUAL_POPULATION_PER_ENTITY)) as u16;
        if count == 0 {
            PopulationRule::Off
        } else {
            PopulationRule::Desktop { count }
        }
    } else {
        PopulationRule::Off
    }
}

#[cfg(windows)]
pub(super) fn handle_api_patch_state(stream: &mut TcpStream, ctx: &WebUiContext, body: &[u8]) {
    let payload: WebPatchPayload = match serde_json::from_slice(body) {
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
    if let Err(err) = apply_web_patch(ctx, payload) {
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
const WORKING_SCENE_NAME: &str = "My scene";

#[cfg(windows)]
fn apply_scene_patch(ctx: &WebUiContext, scene_patch: &WebScenePatch) -> Result<(), String> {
    let reg = ctx
        .bridge
        .content_registry
        .read()
        .map_err(|_| "registry lock poisoned".to_string())?;
    let (base, active_id, is_custom, working_id) = {
        let g = ctx
            .state
            .lock()
            .map_err(|_| "engine state lock poisoned".to_string())?;
        let active_id = g.service.preferences().active_preset_id.clone();
        let snap = g.service.snapshot();
        let is_custom = snap
            .presets
            .iter()
            .any(|p| p.id == active_id && !p.built_in);
        let working_id = snap
            .presets
            .iter()
            .find(|p| !p.built_in && p.spec.name == WORKING_SCENE_NAME)
            .map(|p| p.id.clone());
        (
            g.service.effective_scene(),
            active_id,
            is_custom,
            working_id,
        )
    };
    let mut next = build_composed_scene_from_patch(&base, scene_patch, &reg);
    drop(reg);
    if is_custom {
        return apply_mutation_and_persist(
            ctx,
            "web-scene",
            Mutation::UpdateUserPreset {
                preset_id: active_id,
                preset: next,
            },
        );
    }
    next.name = WORKING_SCENE_NAME.to_string();
    if let Some(pid) = working_id {
        apply_mutation_and_persist(
            ctx,
            "web-scene-upd",
            Mutation::UpdateUserPreset {
                preset_id: pid.clone(),
                preset: next,
            },
        )?;
        apply_mutation_and_persist(
            ctx,
            "web-scene-switch",
            Mutation::SwitchPreset { preset_id: pid },
        )
    } else {
        apply_mutation_and_persist(
            ctx,
            "web-scene-create",
            Mutation::CreateUserPreset { preset: next },
        )
    }
}

#[cfg(windows)]
fn sync_live_weather_for_switched_preset(ctx: &WebUiContext) -> Result<(), String> {
    let maybe_weather = {
        let g = ctx
            .state
            .lock()
            .map_err(|_| "engine state lock poisoned".to_string())?;
        let scene = g.service.effective_scene();
        let is_live = scene
            .composition
            .as_ref()
            .is_some_and(|c| c.style_source == StyleSource::Live);
        let mut weather = g.service.preferences().weather.clone();
        if weather.enabled == is_live {
            None
        } else {
            weather.enabled = is_live;
            Some(weather)
        }
    };
    if let Some(weather) = maybe_weather {
        let patch = seasonify_ipc::PreferencesPatch {
            weather: Some(weather),
            ..Default::default()
        };
        apply_mutation_and_persist(
            ctx,
            "web-preset-weather-sync",
            Mutation::UpdatePreferences { patch },
        )?;
    }
    Ok(())
}

#[cfg(windows)]
fn apply_web_patch(ctx: &WebUiContext, payload: WebPatchPayload) -> Result<(), String> {
    let switched = payload.switch_preset_id.is_some();
    let has_weather_patch = payload
        .preferences
        .as_ref()
        .is_some_and(|p| p.weather.is_some());
    if let Some(paused) = payload.paused {
        apply_mutation_and_persist(ctx, "web-pause", Mutation::SetPaused { paused })?;
    }
    if let Some(preset_id) = payload.switch_preset_id {
        apply_mutation_and_persist(ctx, "web-switch", Mutation::SwitchPreset { preset_id })?;
    }
    if let Some(mut patch) = payload.preferences {
        patch.inactive_frost_doodles = Some(false);
        apply_mutation_and_persist(ctx, "web-prefs", Mutation::UpdatePreferences { patch })?;
    }
    if switched && !has_weather_patch {
        sync_live_weather_for_switched_preset(ctx)?;
    }
    if let Some(scene_patch) = payload.scene {
        apply_scene_patch(ctx, &scene_patch)?;
    }
    Ok(())
}
