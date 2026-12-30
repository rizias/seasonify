use std::sync::Arc;

use seasonify_core::{
    AppPreferences, ContentRegistry, EditablePreset, EngineInstanceId, PresetDefinition, Revision,
    RuntimeStatus, SceneStatusResponse, StateSnapshot, StateToken,
};
use thiserror::Error;

use crate::mutations::append_fitting;
use crate::protocol::{
    IpcErrorCode, IpcReply, IpcRequestBody, MAX_FRAME_BYTES, PROTOCOL_VERSION, RawEnvelope,
    SNAPSHOT_HEADROOM, truncate_utf8,
};

#[derive(Debug, Error)]
pub enum StateInitError {
    #[error("invalid settings: {0}")]
    InvalidSettings(String),
    #[error("duplicate preset id: {0}")]
    DuplicatePresetId(String),
    #[error("missing built-in fallback preset '{0}'")]
    MissingFallback(String),
    #[error("active preset '{0}' does not exist in catalog")]
    MissingActivePreset(String),
}

#[derive(Clone)]
pub struct StateService {
    instance_id: EngineInstanceId,
    pub(crate) revision: Revision,
    pub(crate) fallback_preset_id: String,
    pub(crate) preferences: AppPreferences,
    pub(crate) runtime_status: RuntimeStatus,
    pub(crate) scene_status: SceneStatusResponse,
    pub(crate) presets: Vec<PresetDefinition>,
    pub(crate) active_preview: Option<EditablePreset>,
    pub(crate) content_registry: Arc<ContentRegistry>,
    pub(crate) next_user_seq: u64,
}

impl StateService {
    pub fn try_new(
        instance_id: EngineInstanceId,
        initial_revision: Revision,
        preferences: AppPreferences,
        presets: Vec<PresetDefinition>,
        fallback_preset_id: String,
    ) -> Result<Self, StateInitError> {
        Self::try_new_with_registry(
            instance_id,
            initial_revision,
            preferences,
            presets,
            fallback_preset_id,
            Arc::new(ContentRegistry::with_built_ins()),
        )
    }

    pub fn try_new_with_registry(
        instance_id: EngineInstanceId,
        initial_revision: Revision,
        preferences: AppPreferences,
        presets: Vec<PresetDefinition>,
        fallback_preset_id: String,
        content_registry: Arc<ContentRegistry>,
    ) -> Result<Self, StateInitError> {
        let mut seen = std::collections::HashSet::new();
        let mut max_user_seq = 0u64;
        for p in &presets {
            if !seen.insert(p.id.as_str()) {
                return Err(StateInitError::DuplicatePresetId(p.id.clone()));
            }
            if let Some(num) =
                p.id.strip_prefix("user-")
                    .and_then(|s| s.parse::<u64>().ok())
            {
                max_user_seq = max_user_seq.max(num);
            }
        }
        if !presets
            .iter()
            .any(|p| p.id == fallback_preset_id && p.built_in)
        {
            return Err(StateInitError::MissingFallback(fallback_preset_id));
        }
        if !presets.iter().any(|p| p.id == preferences.active_preset_id) {
            return Err(StateInitError::MissingActivePreset(
                preferences.active_preset_id,
            ));
        }
        let mut presets = presets;
        preferences
            .validate_world_settings()
            .map_err(StateInitError::InvalidSettings)?;
        for p in &mut presets {
            Self::normalize_preset(&mut p.spec, &content_registry);
            p.spec.validate().map_err(StateInitError::InvalidSettings)?;
        }
        Ok(Self {
            instance_id,
            revision: initial_revision,
            fallback_preset_id,
            preferences,
            runtime_status: RuntimeStatus::default(),
            scene_status: SceneStatusResponse::default(),
            presets,
            active_preview: None,
            content_registry,
            next_user_seq: max_user_seq.saturating_add(1),
        })
    }

    pub fn with_defaults(instance_id: impl Into<String>) -> Self {
        Self::with_defaults_and_registry(instance_id, Arc::new(ContentRegistry::with_built_ins()))
    }

    pub fn with_defaults_and_registry(
        instance_id: impl Into<String>,
        content_registry: Arc<ContentRegistry>,
    ) -> Self {
        Self {
            instance_id: EngineInstanceId(instance_id.into()),
            revision: Revision(1),
            fallback_preset_id: "builtin-snow-only".to_string(),
            preferences: AppPreferences::default(),
            runtime_status: RuntimeStatus::default(),
            scene_status: SceneStatusResponse::default(),
            presets: vec![
                PresetDefinition::snow_only(),
                PresetDefinition::cozy_winter(),
                PresetDefinition::quiet_work(),
                PresetDefinition::new_year(),
            ],
            active_preview: None,
            content_registry,
            next_user_seq: 1,
        }
    }

    pub fn set_content_registry(&mut self, registry: Arc<ContentRegistry>) {
        self.content_registry = registry;
    }

    pub fn has_active_preview(&self) -> bool {
        self.active_preview.is_some()
    }

    pub fn snapshot(&self) -> StateSnapshot {
        let mut snapshot = self.snapshot_without_catalog();
        let base = serde_json::to_vec(&snapshot).map_or(usize::MAX, |v| v.len());
        self.add_optional_fields(&mut snapshot, base.saturating_add(SNAPSHOT_HEADROOM));
        snapshot
    }

    pub(crate) fn snapshot_without_catalog(&self) -> StateSnapshot {
        StateSnapshot {
            token: StateToken {
                engine_instance_id: self.instance_id.clone(),
                revision: self.revision,
            },
            preferences: self.preferences.clone(),
            runtime_status: RuntimeStatus {
                available_locales: Vec::new(),
                live_entities_by_pack: std::collections::BTreeMap::default(),
                warnings: Vec::new(),
                pack_diagnostics: Vec::new(),
                ..self.runtime_status.clone()
            },
            presets: self.presets.clone(),
            active_preview: self.active_preview.clone(),
            entity_catalog: Vec::new(),
            fauna_packs: Vec::new(),
            pack_details: Vec::new(),
        }
    }

    pub(crate) fn add_optional_fields(&self, snapshot: &mut StateSnapshot, used: usize) {
        let mut available = MAX_FRAME_BYTES.saturating_sub(used);
        append_fitting(
            &mut snapshot.runtime_status.available_locales,
            self.runtime_status.available_locales.iter(),
            &mut available,
        );
        append_fitting(
            &mut snapshot.runtime_status.warnings,
            self.runtime_status.warnings.iter(),
            &mut available,
        );
        append_fitting(
            &mut snapshot.runtime_status.pack_diagnostics,
            self.runtime_status.pack_diagnostics.iter(),
            &mut available,
        );
        let packs = self.content_registry.pack_summaries();
        let catalog = self.content_registry.catalog_summaries();
        for builtin in [true, false] {
            if !builtin {
                self.append_live_counts(snapshot, &mut available);
            }
            append_fitting(
                &mut snapshot.fauna_packs,
                packs.iter().filter(|p| p.built_in == builtin),
                &mut available,
            );
            self.append_pack_details(snapshot, builtin, &mut available);
            append_fitting(
                &mut snapshot.entity_catalog,
                catalog.iter().filter(|e| e.built_in == builtin),
                &mut available,
            );
        }
    }

    pub(crate) fn append_live_counts(&self, snapshot: &mut StateSnapshot, available: &mut usize) {
        for (id, count) in &self.runtime_status.live_entities_by_pack {
            let map = &mut snapshot.runtime_status.live_entities_by_pack;
            let bytes = serde_json::to_vec(&(id, count)).map_or(usize::MAX, |v| v.len() - 2);
            let Some(left) =
                available.checked_sub(bytes.saturating_add(usize::from(!map.is_empty())))
            else {
                break;
            };
            map.insert(id.clone(), *count);
            *available = left;
        }
    }

    pub(crate) fn append_pack_details(
        &self,
        snapshot: &mut StateSnapshot,
        builtin: bool,
        available: &mut usize,
    ) {
        use seasonify_core::world::PackUiSummary;

        let packs = self
            .content_registry
            .pack_details()
            .iter()
            .filter(|p| p.built_in == builtin);
        let start = snapshot.pack_details.len();
        for pack in packs.clone() {
            let header = PackUiSummary {
                pack_id: pack.pack_id.clone(),
                names: pack.names.clone(),
                version: pack.version.clone(),
                kind: pack.kind,
                built_in: pack.built_in,
                toggles: Vec::new(),
            };
            let bytes = serde_json::to_vec(&header).map_or(usize::MAX, |v| v.len());
            let Some(left) = available
                .checked_sub(bytes.saturating_add(usize::from(!snapshot.pack_details.is_empty())))
            else {
                break;
            };
            snapshot.pack_details.push(header);
            *available = left;
        }
        for (summary, pack) in snapshot.pack_details[start..].iter_mut().zip(packs) {
            append_fitting(&mut summary.toggles, pack.toggles.iter(), available);
        }
    }

    pub fn preferences(&self) -> &AppPreferences {
        &self.preferences
    }

    pub fn presets(&self) -> &[PresetDefinition] {
        &self.presets
    }

    pub fn revision(&self) -> Revision {
        self.revision
    }

    pub fn set_runtime_status(&mut self, mut status: RuntimeStatus) {
        for list in [&mut status.warnings, &mut status.pack_diagnostics] {
            list.truncate(seasonify_core::packs::MAX_PACK_WARNINGS);
            for message in list {
                truncate_utf8(message, 256);
            }
        }
        self.runtime_status = status;
    }

    pub fn set_scene_status(&mut self, status: SceneStatusResponse) {
        self.scene_status = status;
    }

    pub fn scene_status(&self) -> &SceneStatusResponse {
        &self.scene_status
    }

    pub fn effective_scene(&self) -> EditablePreset {
        if let Some(preview) = &self.active_preview {
            return preview.clone();
        }
        self.presets
            .iter()
            .find(|p| p.id == self.preferences.active_preset_id)
            .map_or_else(|| PresetDefinition::cozy_winter().spec, |p| p.spec.clone())
    }

    pub fn cancel_preview_on_disconnect(&mut self) -> bool {
        if self.active_preview.is_some() && self.bump_revision().is_ok() {
            self.active_preview = None;
            return true;
        }
        false
    }

    pub fn to_committed_document(&self) -> seasonify_core::traits::CommittedDocument {
        seasonify_core::traits::CommittedDocument {
            revision: self.revision,
            preferences: self.preferences.clone(),
            user_presets: self
                .presets
                .iter()
                .filter(|p| !p.built_in)
                .cloned()
                .collect(),
        }
    }

    pub fn handle_raw_json(&mut self, bytes: &[u8]) -> IpcReply {
        let envelope: RawEnvelope = match serde_json::from_slice(bytes) {
            Ok(env) => env,
            Err(err) => {
                return IpcReply::error(
                    String::new(),
                    IpcErrorCode::MalformedRequest,
                    format!("invalid envelope json: {err}"),
                    None,
                );
            }
        };

        if envelope.protocol_version != PROTOCOL_VERSION {
            return IpcReply::error(
                envelope.request_id,
                IpcErrorCode::ProtocolMismatch,
                format!(
                    "unsupported protocol {}; server supports {}",
                    envelope.protocol_version, PROTOCOL_VERSION
                ),
                None,
            );
        }

        if let Some(value) = envelope.body.pointer("/op/patch/maxEntities")
            && value.is_number()
            && value.as_u64().is_none_or(|v| u32::try_from(v).is_err())
        {
            return self.err(
                envelope.request_id,
                IpcErrorCode::ValidationError,
                "maxEntities must be an unsigned integer within 16..=65536".into(),
            );
        }

        let body: IpcRequestBody = match serde_json::from_value(envelope.body) {
            Ok(b) => b,
            Err(err) => {
                return self.err(
                    envelope.request_id,
                    IpcErrorCode::MalformedRequest,
                    format!("invalid request body: {err}"),
                );
            }
        };

        self.handle_body(envelope.request_id, body)
    }

    pub fn handle_body(&mut self, request_id: String, body: IpcRequestBody) -> IpcReply {
        match body {
            IpcRequestBody::GetSnapshot => self.ok_snapshot(request_id),
            IpcRequestBody::GetSceneStatus => IpcReply::OkSceneStatus {
                request_id,
                supported_protocol: PROTOCOL_VERSION,
                scene_status: self.scene_status.clone(),
            },
            IpcRequestBody::GetEntityPreviews { entity_ids } => {
                IpcReply::previews(&self.content_registry, request_id, &entity_ids)
            }
            IpcRequestBody::Mutate { expected, op } => {
                if expected.engine_instance_id != self.instance_id
                    || expected.revision != self.revision
                {
                    return self.err(
                        request_id,
                        IpcErrorCode::RevisionConflict,
                        format!(
                            "stale state token: expected {:?}@{}, current {:?}@{}",
                            expected.engine_instance_id.0,
                            expected.revision.0,
                            self.instance_id.0,
                            self.revision.0
                        ),
                    );
                }

                let mut candidate = self.clone();
                let reply = candidate.apply_mutation(request_id, *op);
                if matches!(reply, IpcReply::OkSnapshot { .. }) {
                    *self = candidate;
                }
                reply
            }
        }
    }

    pub(crate) fn bump_revision(&mut self) -> Result<(), IpcErrorCode> {
        let Some(next) = self.revision.next() else {
            return Err(IpcErrorCode::RevisionOverflow);
        };
        self.revision = next;
        Ok(())
    }

    pub(crate) fn err(&self, request_id: String, code: IpcErrorCode, message: String) -> IpcReply {
        IpcReply::error(request_id, code, message, Some(self.snapshot()))
    }

    pub(crate) fn name_exists(&self, candidate: &str, ignore_id: Option<&str>) -> bool {
        let norm = candidate.trim().to_lowercase();
        self.presets.iter().any(|p| {
            ignore_id.is_none_or(|id| p.id != id) && p.spec.name.trim().to_lowercase() == norm
        })
    }
}
