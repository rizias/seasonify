use seasonify_core::{
    AppPreferences, CategorySelection, ContentRegistry, EditablePreset, EntityCategory,
    PresetDefinition, StateSnapshot, WeatherConfig, normalize_legacy_creature_id,
};
use serde::Serialize;

use crate::protocol::{
    IpcErrorCode, IpcReply, MAX_FRAME_BYTES, Mutation, PROTOCOL_VERSION, PreferencesPatch,
    SNAPSHOT_HEADROOM,
};
use crate::service::StateService;

impl StateService {
    pub(crate) fn check_snapshot_frame_budget(
        candidate: &StateSnapshot,
    ) -> Result<(), &'static str> {
        let est_bytes = serde_json::to_vec(candidate).map_or(usize::MAX, |v| v.len());
        if est_bytes.saturating_add(SNAPSHOT_HEADROOM) > MAX_FRAME_BYTES {
            Err("state snapshot reached IPC frame size limit")
        } else {
            Ok(())
        }
    }

    fn dedup_creature_ids(raw_list: &[String]) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::with_capacity(raw_list.len());
        for raw in raw_list {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let canon = normalize_legacy_creature_id(trimmed);
            if seen.insert(canon.clone()) {
                out.push(canon);
            }
        }
        out
    }

    pub(crate) fn normalize_preset(preset: &mut EditablePreset, registry: &ContentRegistry) {
        preset.name = preset.name.trim().to_string();
        preset.enabled_creatures = Self::dedup_creature_ids(&preset.enabled_creatures);
        for sel in preset.category_selections.values_mut() {
            if let CategorySelection::Only { ids } = sel {
                *ids = Self::dedup_creature_ids(ids);
            }
        }
        Self::sync_legacy_layer_flags(preset, registry);
    }

    fn sync_legacy_layer_flags(preset: &mut EditablePreset, registry: &ContentRegistry) {
        if preset.composition.is_some() {
            return;
        }
        if let Some(bird_sel) = preset.category_selections.get(&EntityCategory::Bird) {
            match bird_sel {
                CategorySelection::Only { ids } => {
                    preset.enabled_creatures = ids.clone();
                    preset.layers.titmouse_at_cursor = true;
                }
                CategorySelection::Auto => {
                    preset.enabled_creatures.clear();
                    preset.layers.titmouse_at_cursor = true;
                }
                CategorySelection::Disabled => {
                    preset.enabled_creatures.clear();
                    preset.layers.titmouse_at_cursor = false;
                }
            }
        }
        if let Some(flora_sel) = preset.category_selections.get(&EntityCategory::Flora) {
            preset.layers.spruce_tree = match flora_sel {
                CategorySelection::Disabled => false,
                CategorySelection::Auto => true,
                CategorySelection::Only { ids } => ids
                    .iter()
                    .filter_map(|id| registry.get_entity(id))
                    .any(|def| {
                        def.category == EntityCategory::Flora
                            && registry.legacy_layer_for(def) == Some("spruceTree")
                    }),
            };
        }
        if let Some(veh_sel) = preset.category_selections.get(&EntityCategory::Vehicle) {
            preset.layers.taskbar_cleaner = !matches!(veh_sel, CategorySelection::Disabled);
        }
    }

    pub(crate) fn ok_snapshot(&self, request_id: String) -> IpcReply {
        let mut reply = IpcReply::OkSnapshot {
            request_id,
            supported_protocol: PROTOCOL_VERSION,
            snapshot: self.snapshot_without_catalog(),
        };
        let used = serde_json::to_vec(&reply).map_or(usize::MAX, |v| v.len());
        if let IpcReply::OkSnapshot {
            request_id,
            snapshot,
            ..
        } = &mut reply
        {
            if used > MAX_FRAME_BYTES {
                return IpcReply::error(
                    std::mem::take(request_id),
                    IpcErrorCode::ValidationError,
                    "snapshot exceeds IPC frame limit even without catalog".into(),
                    None,
                );
            }
            self.add_optional_fields(snapshot, used);
        }
        reply
    }

    pub(crate) fn apply_mutation(&mut self, request_id: String, op: Mutation) -> IpcReply {
        match op {
            Mutation::SetPaused { paused } => self.mutate_set_paused(request_id, paused),
            Mutation::SwitchPreset { preset_id } => {
                self.mutate_switch_preset(request_id, preset_id)
            }
            Mutation::CreateUserPreset { preset } => self.mutate_create_preset(request_id, preset),
            Mutation::UpdateUserPreset { preset_id, preset } => {
                self.mutate_update_preset(request_id, &preset_id, preset)
            }
            Mutation::DeleteUserPreset { preset_id } => {
                self.mutate_delete_preset(request_id, &preset_id)
            }
            Mutation::SetPreview { preview } => self.mutate_set_preview(request_id, preview),
            Mutation::CancelPreview => self.mutate_cancel_preview(request_id),
            Mutation::UpdatePreferences { patch } => {
                self.mutate_update_preferences(request_id, &patch)
            }
        }
    }

    fn mutate_set_paused(&mut self, request_id: String, paused: bool) -> IpcReply {
        if self.preferences.user_paused != paused {
            if let Err(code) = self.bump_revision() {
                return self.err(request_id, code, "revision overflow".into());
            }
            self.preferences.user_paused = paused;
        }
        self.ok_snapshot(request_id)
    }

    fn mutate_switch_preset(&mut self, request_id: String, preset_id: String) -> IpcReply {
        if !self.presets.iter().any(|p| p.id == preset_id) {
            return self.err(
                request_id,
                IpcErrorCode::PresetNotFound,
                format!("preset '{preset_id}' not found"),
            );
        }
        if self.preferences.active_preset_id != preset_id || self.active_preview.is_some() {
            if let Err(code) = self.bump_revision() {
                return self.err(request_id, code, "revision overflow".into());
            }
            self.preferences.active_preset_id = preset_id;
            self.active_preview = None;
        }
        self.ok_snapshot(request_id)
    }

    fn allocate_user_preset_id(&self) -> Option<(u64, String)> {
        let mut seq = self.next_user_seq;
        loop {
            let candidate = format!("user-{seq}");
            if !self.presets.iter().any(|p| p.id == candidate) {
                return Some((seq, candidate));
            }
            seq = seq.checked_add(1)?;
        }
    }

    fn mutate_create_preset(&mut self, request_id: String, mut preset: EditablePreset) -> IpcReply {
        Self::normalize_preset(&mut preset, &self.content_registry);
        if let Err(msg) = preset.validate() {
            return self.err(request_id, IpcErrorCode::ValidationError, msg);
        }
        if self.name_exists(&preset.name, None) {
            return self.err(
                request_id,
                IpcErrorCode::DuplicatePresetName,
                format!("preset name '{}' already exists", preset.name),
            );
        }
        let Some((seq, id)) = self.allocate_user_preset_id() else {
            return self.err(
                request_id,
                IpcErrorCode::ValidationError,
                "preset id sequence exhausted".into(),
            );
        };
        let mut candidate_snap = self.snapshot_without_catalog();
        candidate_snap.presets.push(PresetDefinition {
            id: id.clone(),
            built_in: false,
            spec: preset.clone(),
        });
        if let Err(msg) = Self::check_snapshot_frame_budget(&candidate_snap) {
            return self.err(request_id, IpcErrorCode::ValidationError, msg.into());
        }
        if let Err(code) = self.bump_revision() {
            return self.err(request_id, code, "revision overflow".into());
        }
        self.next_user_seq = seq.saturating_add(1);
        self.presets.push(PresetDefinition {
            id: id.clone(),
            built_in: false,
            spec: preset,
        });
        self.preferences.active_preset_id = id;
        self.active_preview = None;
        self.ok_snapshot(request_id)
    }

    fn mutate_update_preset(
        &mut self,
        request_id: String,
        preset_id: &str,
        mut preset: EditablePreset,
    ) -> IpcReply {
        Self::normalize_preset(&mut preset, &self.content_registry);
        if let Err(msg) = preset.validate() {
            return self.err(request_id, IpcErrorCode::ValidationError, msg);
        }
        let Some(existing) = self.presets.iter().find(|p| p.id == preset_id) else {
            return self.err(
                request_id,
                IpcErrorCode::PresetNotFound,
                format!("preset '{preset_id}' not found"),
            );
        };
        if existing.built_in {
            return self.err(
                request_id,
                IpcErrorCode::ReadOnlyPreset,
                format!("built-in preset '{preset_id}' cannot be overwritten"),
            );
        }
        if self.name_exists(&preset.name, Some(preset_id)) {
            return self.err(
                request_id,
                IpcErrorCode::DuplicatePresetName,
                format!("preset name '{}' already exists", preset.name),
            );
        }
        let mut candidate_snap = self.snapshot_without_catalog();
        if let Some(target) = candidate_snap
            .presets
            .iter_mut()
            .find(|p| p.id == preset_id)
        {
            target.spec = preset.clone();
        }
        candidate_snap.active_preview = None;
        if let Err(msg) = Self::check_snapshot_frame_budget(&candidate_snap) {
            return self.err(request_id, IpcErrorCode::ValidationError, msg.into());
        }
        if let Err(code) = self.bump_revision() {
            return self.err(request_id, code, "revision overflow".into());
        }
        if let Some(target) = self.presets.iter_mut().find(|p| p.id == preset_id) {
            target.spec = preset;
        }
        self.active_preview = None;
        self.ok_snapshot(request_id)
    }

    fn mutate_delete_preset(&mut self, request_id: String, preset_id: &str) -> IpcReply {
        let Some(existing) = self.presets.iter().find(|p| p.id == preset_id) else {
            return self.err(
                request_id,
                IpcErrorCode::PresetNotFound,
                format!("preset '{preset_id}' not found"),
            );
        };
        if existing.built_in {
            return self.err(
                request_id,
                IpcErrorCode::ReadOnlyPreset,
                format!("built-in preset '{preset_id}' cannot be deleted"),
            );
        }
        if let Err(code) = self.bump_revision() {
            return self.err(request_id, code, "revision overflow".into());
        }
        self.presets.retain(|p| p.id != preset_id);
        if self.preferences.active_preset_id == preset_id {
            self.preferences.active_preset_id = self.fallback_preset_id.clone();
            self.active_preview = None;
        }
        self.ok_snapshot(request_id)
    }

    fn mutate_set_preview(&mut self, request_id: String, mut preview: EditablePreset) -> IpcReply {
        Self::normalize_preset(&mut preview, &self.content_registry);
        if let Err(msg) = preview.validate() {
            return self.err(request_id, IpcErrorCode::ValidationError, msg);
        }
        let committed = self
            .presets
            .iter()
            .find(|p| p.id == self.preferences.active_preset_id)
            .map(|p| &p.spec);
        let normalized = (committed != Some(&preview)).then_some(preview);
        if self.active_preview != normalized {
            let mut candidate_snap = self.snapshot_without_catalog();
            candidate_snap.active_preview.clone_from(&normalized);
            if let Err(msg) = Self::check_snapshot_frame_budget(&candidate_snap) {
                return self.err(request_id, IpcErrorCode::ValidationError, msg.into());
            }
            if let Err(code) = self.bump_revision() {
                return self.err(request_id, code, "revision overflow".into());
            }
            self.active_preview = normalized;
        }
        self.ok_snapshot(request_id)
    }

    fn mutate_cancel_preview(&mut self, request_id: String) -> IpcReply {
        if self.active_preview.is_some() {
            if let Err(code) = self.bump_revision() {
                return self.err(request_id, code, "revision overflow".into());
            }
            self.active_preview = None;
        }
        self.ok_snapshot(request_id)
    }

    fn sanitize_weather_patch(&self, mut w: WeatherConfig) -> WeatherConfig {
        let cc: String = w
            .country_code
            .trim()
            .chars()
            .filter(char::is_ascii_alphabetic)
            .take(2)
            .collect::<String>()
            .to_ascii_uppercase();
        w.country_code = if cc.len() == 2 {
            cc
        } else {
            self.preferences.weather.country_code.clone()
        };
        w.city = w.city.trim().chars().take(64).collect();
        if w.pinned_coords_deg().is_none() {
            w.latitude_micro = None;
            w.longitude_micro = None;
        }
        w.openweather_api_key = w.openweather_api_key.trim().chars().take(128).collect();
        w
    }

    fn apply_world_and_frost_patch(next: &mut AppPreferences, patch: &PreferencesPatch) {
        if let Some(max) = patch.max_entities {
            next.max_entities = max;
        }
        if let Some(ids) = &patch.disabled_pack_ids {
            next.disabled_pack_ids.clone_from(ids);
        }
        if let Some(id) = &patch.exclusive_world_pack_id {
            next.exclusive_world_pack_id = (!id.is_empty()).then(|| id.clone());
            if !id.is_empty() && patch.disabled_pack_ids.is_none() {
                next.disabled_pack_ids.retain(|disabled| disabled != id);
            }
        }
        if let Some(cadence) = patch.ambient_cadence {
            next.ambient_cadence = cadence;
        }
        if let Some(mode) = patch.inactive_frost_mode {
            next.inactive_frost_mode = mode;
        }
        if let Some(delay) = patch.inactive_frost_delay_sec {
            next.inactive_frost_delay_sec = delay;
        }
        if let Some(opacity) = patch.inactive_frost_opacity_pct {
            next.inactive_frost_opacity_pct = opacity;
        }
        if let Some(doodles) = patch.inactive_frost_doodles {
            next.inactive_frost_doodles = doodles;
        }
        if let Some(persist) = patch.persist_world {
            next.persist_world = persist;
        }
    }

    fn build_patched_preferences(
        &self,
        patch: &PreferencesPatch,
        sanitized_weather: Option<&WeatherConfig>,
    ) -> Option<AppPreferences> {
        let mut next = self.preferences.clone();
        Self::apply_world_and_frost_patch(&mut next, patch);
        if let Some(m) = &patch.monitors {
            next.monitors = m.clone();
        }
        if let Some(v) = patch.pause_on_fullscreen {
            next.pause_on_fullscreen = v;
        }
        if let Some(v) = patch.exclude_from_capture {
            next.exclude_from_capture = v;
        }
        if let Some(v) = patch.battery_saver {
            next.battery_saver = v;
        }
        if let Some(v) = patch.autostart_hkcu {
            next.autostart_hkcu = v;
        }
        if let Some(lang) = &patch.language {
            next.language = lang.clone();
        }
        if let Some(w) = sanitized_weather {
            if w.country_code.len() == 2 {
                next.region_code.clone_from(&w.country_code);
            }
            next.weather = w.clone();
        }
        (next != self.preferences).then_some(next)
    }

    fn validate_pack_patch(&self, patch: &PreferencesPatch) -> Result<(), String> {
        if let Some(id) = &patch.exclusive_world_pack_id
            && !id.is_empty()
            && !self.content_registry.is_exclusive_pack_selectable(id)
        {
            return Err("exclusiveWorldPackId must identify an installed pack".into());
        }
        if let Some(ids) = &patch.disabled_pack_ids {
            for id in ids {
                let pack = self
                    .content_registry
                    .pack_details()
                    .iter()
                    .find(|p| p.pack_id == *id);
                if pack.is_some_and(|p| p.built_in || p.kind != seasonify_core::PackKind::Addon) {
                    return Err("only external addon packs can be disabled".into());
                }
            }
        }
        Ok(())
    }

    fn mutate_update_preferences(
        &mut self,
        request_id: String,
        patch: &PreferencesPatch,
    ) -> IpcReply {
        if let Err(msg) = self.validate_pack_patch(patch) {
            return self.err(request_id, IpcErrorCode::ValidationError, msg);
        }
        let sanitized_weather = patch
            .weather
            .clone()
            .map(|w| self.sanitize_weather_patch(w));
        if let Some(next_prefs) = self.build_patched_preferences(patch, sanitized_weather.as_ref())
        {
            if let Err(msg) = next_prefs.validate_world_settings() {
                return self.err(request_id, IpcErrorCode::ValidationError, msg);
            }
            let mut candidate_snap = self.snapshot_without_catalog();
            candidate_snap.preferences = next_prefs.clone();
            if let Err(msg) = Self::check_snapshot_frame_budget(&candidate_snap) {
                return self.err(request_id, IpcErrorCode::ValidationError, msg.into());
            }
            if let Err(code) = self.bump_revision() {
                return self.err(request_id, code, "revision overflow".into());
            }
            self.preferences = next_prefs;
        }
        self.ok_snapshot(request_id)
    }
}

pub(crate) fn append_fitting<'a, T: Serialize + Clone + 'a>(
    out: &mut Vec<T>,
    entries: impl Iterator<Item = &'a T>,
    available: &mut usize,
) {
    for entry in entries {
        let bytes = serde_json::to_vec(entry).map_or(usize::MAX, |v| v.len());
        let Some(left) = available.checked_sub(bytes.saturating_add(usize::from(!out.is_empty())))
        else {
            break;
        };
        out.push(entry.clone());
        *available = left;
    }
}
