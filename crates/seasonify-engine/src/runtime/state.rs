use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use seasonify_core::traits::CommittedDocument;
use seasonify_core::{
    ConfigStore, ContentRegistry, EngineInstanceId, LocaleCatalog, PresetDefinition, Revision,
    RuntimeStatus,
};
use seasonify_ipc::{
    IpcReply, IpcRequestBody, Mutation, StateService, handle_preview_request_lockfree,
};

use crate::config_store::FileConfigStore;

#[cfg(windows)]
use crate::win32::{
    autostart,
    pipe::{NamedPipeServer, PipeHandler},
};

pub(super) struct PendingPersist {
    store: Option<FileConfigStore>,
    prev_persisted_rev: Revision,
    new_rev: Revision,
    doc: Option<CommittedDocument>,
    desired_autostart: bool,
    need_autostart: bool,
}

pub(super) struct SharedEngineState {
    pub(super) service: StateService,
    pub(super) locales: LocaleCatalog,
    store: Option<FileConfigStore>,
    last_persisted_rev: Revision,
    last_autostart: bool,
    preview_owner_conn: Option<u64>,
    pub(super) last_persist_warning: Option<String>,
    pub(super) pack_warnings: Vec<String>,
}

impl SharedEngineState {
    pub(super) fn new(
        instance_id: String,
        store: Option<FileConfigStore>,
        content_registry: Arc<ContentRegistry>,
        pack_warnings: Vec<String>,
        locales: &LocaleCatalog,
    ) -> Self {
        let built_ins = vec![
            PresetDefinition::snow_only(),
            PresetDefinition::cozy_winter(),
            PresetDefinition::quiet_work(),
            PresetDefinition::new_year(),
        ];

        let (mut service, rev) = if let Some(st) = &store
            && let Ok(doc) = st.load()
        {
            let mut presets = built_ins;
            presets.extend(doc.user_presets);
            let mut prefs = doc.preferences;
            prefs.inactive_frost_doodles = false;
            for preset in &mut presets {
                if let Some(comp) = preset.spec.composition.as_mut() {
                    comp.inactive_frost.doodles_enabled = false;
                }
            }
            if !presets.iter().any(|p| p.id == prefs.active_preset_id) {
                prefs.active_preset_id = "builtin-snow-only".to_string();
            }
            let svc = StateService::try_new_with_registry(
                EngineInstanceId(instance_id.clone()),
                doc.revision,
                prefs,
                presets,
                "builtin-snow-only".to_string(),
                Arc::clone(&content_registry),
            )
            .unwrap_or_else(|_| {
                StateService::with_defaults_and_registry(instance_id, Arc::clone(&content_registry))
            });
            let r = svc.revision();
            (svc, r)
        } else {
            let svc = StateService::with_defaults_and_registry(instance_id, content_registry);
            let r = svc.revision();
            (svc, r)
        };

        service.set_runtime_status(RuntimeStatus {
            available_locales: locales.available_locales(),
            ..RuntimeStatus::default()
        });
        let last_autostart = service.preferences().autostart_hkcu;
        Self {
            service,
            locales: locales.clone(),
            store,
            last_persisted_rev: rev,
            last_autostart,
            preview_owner_conn: None,
            last_persist_warning: None,
            pack_warnings,
        }
    }

    pub(super) fn extract_pending_persist(&self) -> Option<PendingPersist> {
        if self.service.has_active_preview() {
            return None;
        }
        let new_rev = self.service.revision();
        let desired_autostart = self.service.preferences().autostart_hkcu;
        let rev_dirty = new_rev != self.last_persisted_rev;
        let need_autostart = desired_autostart != self.last_autostart;
        if !rev_dirty && !need_autostart {
            return None;
        }
        let doc = if self.store.is_some() && rev_dirty {
            Some(self.service.to_committed_document())
        } else {
            None
        };
        Some(PendingPersist {
            store: self.store.clone(),
            prev_persisted_rev: self.last_persisted_rev,
            new_rev,
            doc,
            desired_autostart,
            need_autostart,
        })
    }
}

#[cfg(windows)]
pub(super) struct EnginePipeBridge {
    pub(super) state: Arc<Mutex<SharedEngineState>>,
    pub(super) content_registry: RwLock<Arc<ContentRegistry>>,
    persist_mutex: Mutex<()>,
}

#[cfg(windows)]
impl EnginePipeBridge {
    pub(super) fn new(
        state: Arc<Mutex<SharedEngineState>>,
        content_registry: Arc<ContentRegistry>,
    ) -> Self {
        Self {
            state,
            content_registry: RwLock::new(content_registry),
            persist_mutex: Mutex::new(()),
        }
    }

    pub(super) fn swap_content_registry(&self, next: Arc<ContentRegistry>) {
        if let Ok(mut guard) = self.content_registry.write() {
            *guard = next;
        }
    }

    pub(super) fn persist_outside_lock(&self, initial: PendingPersist) -> Result<(), String> {
        let Ok(_persist_guard) = self.persist_mutex.lock() else {
            return Err("persist mutex poisoned".into());
        };

        let mut task = initial;
        if let Ok(g) = self.state.lock() {
            if g.last_persisted_rev >= task.new_rev && !task.need_autostart {
                return Ok(());
            }
            if g.last_persisted_rev >= task.new_rev {
                task.doc = None;
                if g.service.revision() > task.new_rev {
                    return Ok(());
                }
            } else {
                task.prev_persisted_rev = g.last_persisted_rev;
            }
            if !g.service.has_active_preview() && g.service.revision() > task.new_rev {
                task.desired_autostart = g.service.preferences().autostart_hkcu;
            }
            task.need_autostart = task.desired_autostart != g.last_autostart;
            if task.doc.is_none() && !task.need_autostart {
                return Ok(());
            }
        }

        let disk_err = if let (Some(store), Some(doc)) = (&task.store, &task.doc) {
            store
                .commit(task.prev_persisted_rev, doc)
                .err()
                .map(|err| format!("Failed to save settings to disk: {err}"))
        } else {
            None
        };

        let autostart_ok = if disk_err.is_none() && task.need_autostart {
            std::env::current_exe()
                .ok()
                .is_some_and(|exe| autostart::set_registered(task.desired_autostart, &exe).is_ok())
        } else {
            false
        };

        if let Ok(mut g) = self.state.lock() {
            if let Some(ref msg) = disk_err {
                g.last_persist_warning = Some(msg.clone());
            } else if task.doc.is_some() && task.new_rev >= g.last_persisted_rev {
                g.last_persisted_rev = task.new_rev;
                g.last_persist_warning = None;
            }
            if autostart_ok {
                g.last_autostart = task.desired_autostart;
            }
        }

        match disk_err {
            Some(msg) => Err(msg),
            None => Ok(()),
        }
    }

    pub(super) fn apply_local_mutation(&self, req_id: &str, op: Mutation) {
        let pending = if let Ok(mut g) = self.state.lock() {
            let tok = g.service.snapshot().token;
            let _ = g.service.handle_body(
                req_id.into(),
                IpcRequestBody::Mutate {
                    expected: tok,
                    op: Box::new(op),
                },
            );
            g.extract_pending_persist()
        } else {
            None
        };
        if let Some(p) = pending {
            let _ = self.persist_outside_lock(p);
        }
    }
}

#[cfg(windows)]
impl PipeHandler for EnginePipeBridge {
    fn handle_request(&self, conn_id: u64, raw_json: &[u8]) -> Vec<u8> {
        let reg_snapshot = self.content_registry.read().ok().map(|g| Arc::clone(&*g));
        if let Some(reg) = reg_snapshot
            && let Some(preview_reply) = handle_preview_request_lockfree(&reg, raw_json)
        {
            return serde_json::to_vec(&preview_reply).unwrap_or_else(|_| b"{}".to_vec());
        }

        let (mut reply, pending_persist) = if let Ok(mut guard) = self.state.lock() {
            let r = guard.service.handle_raw_json(raw_json);
            let pending = if matches!(r, IpcReply::OkSnapshot { .. }) {
                guard.preview_owner_conn = if guard.service.has_active_preview() {
                    Some(conn_id)
                } else {
                    None
                };
                guard.extract_pending_persist()
            } else {
                None
            };
            (r, pending)
        } else {
            let poisoned = IpcReply::Err {
                request_id: String::new(),
                supported_protocol: seasonify_ipc::PROTOCOL_VERSION,
                code: seasonify_ipc::IpcErrorCode::MalformedRequest,
                message: "engine state lock poisoned".into(),
                latest_snapshot: None,
            };
            return serde_json::to_vec(&poisoned).unwrap_or_else(|_| b"{}".to_vec());
        };

        if let Some(pending) = pending_persist
            && let Err(err_msg) = self.persist_outside_lock(pending)
        {
            let req_id = match reply {
                IpcReply::OkSnapshot { request_id, .. }
                | IpcReply::OkPreviews { request_id, .. }
                | IpcReply::OkSceneStatus { request_id, .. }
                | IpcReply::Err { request_id, .. } => request_id,
            };
            let latest_snapshot = self.state.lock().ok().map(|g| g.service.snapshot());
            reply = IpcReply::error(
                req_id,
                seasonify_ipc::IpcErrorCode::ValidationError,
                err_msg,
                latest_snapshot,
            );
        }

        serde_json::to_vec(&reply).unwrap_or_else(|_| b"{}".to_vec())
    }

    fn on_client_disconnected(&self, conn_id: u64) {
        if let Ok(mut guard) = self.state.lock()
            && guard.preview_owner_conn == Some(conn_id)
        {
            guard.preview_owner_conn = None;
            guard.service.cancel_preview_on_disconnect();
        }
    }
}

#[cfg(windows)]
pub fn run_ipc_test_server(pipe_name: String, watchdog: Duration) {
    let content_registry = Arc::new(ContentRegistry::with_built_ins());
    let state = Arc::new(Mutex::new(SharedEngineState::new(
        format!("eng-test-{}", std::process::id()),
        None,
        Arc::clone(&content_registry),
        Vec::new(),
        &LocaleCatalog::load(&crate::pack_reloader::resolve_resource_dir("locales")),
    )));
    let bridge = Arc::new(EnginePipeBridge::new(state, content_registry));
    let mut server = match NamedPipeServer::try_start(pipe_name, bridge) {
        Ok(srv) => srv,
        Err(err) => {
            eprintln!("Seasonify IPC pipe bind failed: {err}");
            std::process::exit(1);
        }
    };
    println!("READY {}", server.pipe_name());
    std::thread::sleep(watchdog);
    server.shutdown();
}
