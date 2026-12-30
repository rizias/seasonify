use seasonify_core::{
    AmbientCadence, AppLanguage, ContentRegistry, EditablePreset, EntityPreviewData,
    InactiveFrostMode, MonitorSelection, SceneStatusResponse, StateSnapshot, StateToken,
    WeatherConfig,
};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use thiserror::Error;

pub const PROTOCOL_VERSION: u32 = 2;
pub const MAX_FRAME_BYTES: usize = 256 * 1024;
pub(crate) const SNAPSHOT_HEADROOM: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawEnvelope {
    pub protocol_version: u32,
    pub request_id: String,
    pub body: serde_json::Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesPatch {
    pub max_entities: Option<u32>,
    pub disabled_pack_ids: Option<Vec<String>>,
    pub exclusive_world_pack_id: Option<String>,
    #[serde(default)]
    pub ambient_cadence: Option<AmbientCadence>,
    #[serde(default)]
    pub inactive_frost_mode: Option<InactiveFrostMode>,
    #[serde(default)]
    pub inactive_frost_delay_sec: Option<u16>,
    #[serde(default)]
    pub inactive_frost_opacity_pct: Option<u8>,
    #[serde(default)]
    pub inactive_frost_doodles: Option<bool>,
    pub persist_world: Option<bool>,
    pub monitors: Option<MonitorSelection>,
    pub pause_on_fullscreen: Option<bool>,
    pub exclude_from_capture: Option<bool>,
    pub battery_saver: Option<bool>,
    pub autostart_hkcu: Option<bool>,
    #[serde(default)]
    pub language: Option<AppLanguage>,
    #[serde(default)]
    pub weather: Option<WeatherConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Mutation {
    SetPaused {
        paused: bool,
    },
    SwitchPreset {
        preset_id: String,
    },
    CreateUserPreset {
        preset: EditablePreset,
    },
    UpdateUserPreset {
        preset_id: String,
        preset: EditablePreset,
    },
    DeleteUserPreset {
        preset_id: String,
    },
    SetPreview {
        preview: EditablePreset,
    },
    CancelPreview,
    UpdatePreferences {
        patch: PreferencesPatch,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum IpcRequestBody {
    GetSnapshot,
    GetSceneStatus,
    GetEntityPreviews {
        entity_ids: Vec<String>,
    },
    Mutate {
        expected: StateToken,
        op: Box<Mutation>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IpcErrorCode {
    ProtocolMismatch,
    MalformedRequest,
    RevisionConflict,
    ValidationError,
    PresetNotFound,
    ReadOnlyPreset,
    DuplicatePresetName,
    RevisionOverflow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum IpcReply {
    OkSnapshot {
        request_id: String,
        supported_protocol: u32,
        snapshot: StateSnapshot,
    },
    OkPreviews {
        request_id: String,
        supported_protocol: u32,
        previews: Vec<EntityPreviewData>,
    },
    OkSceneStatus {
        request_id: String,
        supported_protocol: u32,
        scene_status: SceneStatusResponse,
    },
    Err {
        request_id: String,
        supported_protocol: u32,
        code: IpcErrorCode,
        message: String,
        latest_snapshot: Option<StateSnapshot>,
    },
}

pub(crate) fn truncate_utf8(text: &mut String, limit: usize) {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

impl IpcReply {
    pub(crate) fn fits(&self) -> bool {
        serde_json::to_vec(self).is_ok_and(|bytes| bytes.len() <= MAX_FRAME_BYTES)
    }

    pub fn error(
        request_id: String,
        code: IpcErrorCode,
        mut message: String,
        latest_snapshot: Option<StateSnapshot>,
    ) -> Self {
        truncate_utf8(&mut message, 256);
        let mut reply = Self::Err {
            request_id,
            supported_protocol: PROTOCOL_VERSION,
            code,
            message,
            latest_snapshot,
        };
        if reply.fits() {
            return reply;
        }
        if let Self::Err {
            latest_snapshot, ..
        } = &mut reply
        {
            *latest_snapshot = None;
        }
        if !reply.fits()
            && let Self::Err { request_id, .. } = &mut reply
        {
            request_id.clear();
        }
        reply
    }

    pub(crate) fn previews(registry: &ContentRegistry, request_id: String, ids: &[String]) -> Self {
        let reply = Self::OkPreviews {
            request_id,
            supported_protocol: PROTOCOL_VERSION,
            previews: registry.get_previews_batch(ids),
        };
        if !reply.fits()
            && let Self::OkPreviews { request_id, .. } = reply
        {
            return Self::error(
                request_id,
                IpcErrorCode::ValidationError,
                "previews exceed IPC frame limit".into(),
                None,
            );
        }
        reply
    }
}

pub fn handle_preview_request_lockfree(
    registry: &ContentRegistry,
    raw_json: &[u8],
) -> Option<IpcReply> {
    let env: RawEnvelope = serde_json::from_slice(raw_json).ok()?;
    if env.protocol_version != PROTOCOL_VERSION {
        return None;
    }
    let body: IpcRequestBody = serde_json::from_value(env.body).ok()?;
    match body {
        IpcRequestBody::GetEntityPreviews { entity_ids } => {
            Some(IpcReply::previews(registry, env.request_id, &entity_ids))
        }
        _ => None,
    }
}

#[derive(Debug, Error)]
pub enum FrameError {
    #[error("frame exceeds max size ({0} > {MAX_FRAME_BYTES})")]
    TooLarge(usize),
    #[error("empty frame")]
    Empty,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> Result<(), FrameError> {
    if payload.is_empty() {
        return Err(FrameError::Empty);
    }
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(payload.len()));
    }
    let len = payload.len() as u32;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()?;
    Ok(())
}

pub fn read_frame<R: Read>(reader: &mut R) -> Result<Vec<u8>, FrameError> {
    let mut header = [0u8; 4];
    reader.read_exact(&mut header)?;
    let len = u32::from_le_bytes(header) as usize;
    if len == 0 {
        return Err(FrameError::Empty);
    }
    if len > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(len));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(buf)
}
