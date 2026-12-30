mod overlapped;
use overlapped::{read_frame_overlapped, wait_overlapped, write_frame_overlapped};
use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

use seasonify_ipc::{FrameError, MAX_FRAME_BYTES};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED,
    HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

pub fn default_pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "local".to_string());
    let clean: String = user
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!(r"\\.\pipe\Seasonify.v1.{clean}")
}

pub trait PipeHandler: Send + Sync + 'static {
    fn handle_request(&self, conn_id: u64, raw_json: &[u8]) -> Vec<u8>;
    fn on_client_disconnected(&self, conn_id: u64);
}

struct SafeEvent(usize);

impl SafeEvent {
    #[allow(unsafe_code)]
    fn new_manual_reset() -> io::Result<Self> {
        // SAFETY: `CreateEventW` with null attributes/name allocates a fresh anonymous kernel event handle.
        let h = unsafe { CreateEventW(None, true, false, None) }
            .map_err(|e| io::Error::other(format!("CreateEventW failed: {e}")))?;
        if h.is_invalid() || h.0.is_null() {
            return Err(io::Error::other(
                "CreateEventW returned null/invalid handle",
            ));
        }
        Ok(Self(h.0 as usize))
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0 as *mut core::ffi::c_void)
    }

    #[allow(unsafe_code)]
    fn set(&self) {
        // SAFETY: `self.handle()` is a valid live Win32 event handle owned until `Drop`.
        let _ = unsafe { SetEvent(self.handle()) };
    }

    #[allow(unsafe_code)]
    fn reset(&self) {
        // SAFETY: `self.handle()` is a valid live Win32 event handle owned until `Drop`.
        let _ = unsafe { ResetEvent(self.handle()) };
    }

    #[allow(unsafe_code)]
    fn wait_ms(&self, ms: u32) {
        // SAFETY: `self.handle()` is a valid non-null event handle and `ms` is a bounded timeout.
        let _ = unsafe { WaitForSingleObject(self.handle(), ms) };
    }
}

#[allow(unsafe_code)]
impl Drop for SafeEvent {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: `self.0` was created by `CreateEventW` and is closed exactly once on drop.
            let _ = unsafe { CloseHandle(self.handle()) };
        }
    }
}

pub struct NamedPipeServer {
    pipe_name: String,
    stop: Arc<AtomicBool>,
    shutdown_event: Option<Arc<SafeEvent>>,
    client_handles: Arc<Mutex<Vec<JoinHandle<()>>>>,
    handle: Option<JoinHandle<()>>,
}

impl NamedPipeServer {
    pub fn try_start<H: PipeHandler>(pipe_name: String, handler: Arc<H>) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let client_handles = Arc::new(Mutex::new(Vec::<JoinHandle<()>>::new()));
        let raw_shutdown_ev = SafeEvent::new_manual_reset()
            .map_err(|e| format!("failed to create shutdown event: {e}"))?;
        let shutdown_event = Arc::new(raw_shutdown_ev);
        let stop_bg = Arc::clone(&stop);
        let shutdown_bg = Arc::clone(&shutdown_event);
        let clients_bg = Arc::clone(&client_handles);
        let name_bg = pipe_name.clone();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

        let handle = thread::Builder::new()
            .name("seasonify-ipc-pipe".into())
            .spawn(move || {
                run_pipe_loop(
                    &name_bg,
                    &stop_bg,
                    &shutdown_bg,
                    &handler,
                    &clients_bg,
                    Some(ready_tx),
                );
            })
            .map_err(|e| format!("failed to spawn IPC pipe thread: {e}"))?;

        let mut server = Self {
            pipe_name,
            stop,
            shutdown_event: Some(shutdown_event),
            client_handles,
            handle: Some(handle),
        };

        match ready_rx.recv_timeout(std::time::Duration::from_secs(2)) {
            Ok(Ok(())) => Ok(server),
            Ok(Err(err)) => {
                server.shutdown();
                Err(err)
            }
            Err(err) => {
                server.shutdown();
                Err(format!("named pipe startup timed out: {err}"))
            }
        }
    }

    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    pub fn shutdown(&mut self) {
        if self.handle.is_none() {
            return;
        }
        self.stop.store(true, Ordering::SeqCst);
        if let Some(ev) = &self.shutdown_event {
            ev.set();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let clients = if let Ok(mut g) = self.client_handles.lock() {
            std::mem::take(&mut *g)
        } else {
            Vec::new()
        };
        for ch in clients {
            let _ = ch.join();
        }
    }
}

impl Drop for NamedPipeServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[allow(unsafe_code)]
fn create_pipe_instance(wide: &[u16], first_instance: bool) -> Result<HANDLE, String> {
    const MAX_CONCURRENT_CLIENTS: u32 = 8;
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: Static SDDL literal is null-terminated UTF-16 and `sd` receives a heap allocation freed via `LocalFree` below.
    let sd_ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:(A;;GA;;;OW)"),
            SDDL_REVISION_1,
            &raw mut sd,
            None,
        )
        .is_ok()
    };
    if !sd_ok {
        return Err("failed to build SDDL security descriptor".into());
    }
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };

    let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first_instance {
        open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: `wide` is null-terminated UTF-16 from `to_wide_null`, and `sa` points to `sd` valid across this call.
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            MAX_CONCURRENT_CLIENTS,
            MAX_FRAME_BYTES as u32,
            MAX_FRAME_BYTES as u32,
            0,
            Some(&raw const sa),
        )
    };
    if !sd.0.is_null() {
        // SAFETY: `sd.0` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW` and must be freed via `LocalFree`.
        let _ = unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    }
    if pipe == INVALID_HANDLE_VALUE {
        Err("CreateNamedPipeW returned INVALID_HANDLE_VALUE".into())
    } else {
        Ok(pipe)
    }
}

#[allow(unsafe_code)]
fn disconnect_and_close_pipe(pipe: HANDLE) {
    // SAFETY: `pipe` is an owned server named-pipe handle no longer used after disconnecting and closing.
    unsafe {
        let _ = DisconnectNamedPipe(pipe);
        let _ = CloseHandle(pipe);
    }
}

fn spawn_pipe_client_worker<H: PipeHandler>(
    pipe: HANDLE,
    conn_id: u64,
    stop: &Arc<AtomicBool>,
    shutdown_ev: &Arc<SafeEvent>,
    handler: &Arc<H>,
    client_handles: &Arc<Mutex<Vec<JoinHandle<()>>>>,
) {
    if let Ok(mut g) = client_handles.lock() {
        g.retain(|h| !h.is_finished());
    }
    let raw_handle = pipe.0 as usize;
    let stop_c = Arc::clone(stop);
    let shutdown_c = Arc::clone(shutdown_ev);
    let handler_c = Arc::clone(handler);

    let spawned = thread::Builder::new()
        .name(format!("seasonify-ipc-c{conn_id}"))
        .spawn(move || {
            let h = HANDLE(raw_handle as *mut core::ffi::c_void);
            if let Ok(io_ev) = SafeEvent::new_manual_reset() {
                while !stop_c.load(Ordering::SeqCst) {
                    let Ok(req_bytes) = read_frame_overlapped(h, &io_ev, &shutdown_c, &stop_c)
                    else {
                        break;
                    };
                    let reply_bytes = handler_c.handle_request(conn_id, &req_bytes);
                    if write_frame_overlapped(h, &reply_bytes, &io_ev, &shutdown_c, &stop_c)
                        .is_err()
                    {
                        break;
                    }
                }
            }
            disconnect_and_close_pipe(h);
            handler_c.on_client_disconnected(conn_id);
        });
    match spawned {
        Ok(jh) => {
            if let Ok(mut g) = client_handles.lock() {
                g.push(jh);
            }
        }
        Err(_) => disconnect_and_close_pipe(pipe),
    }
}

#[allow(unsafe_code)]
fn accept_client_overlapped(
    pipe: HANDLE,
    accept_ev: &SafeEvent,
    shutdown_ev: &SafeEvent,
    stop: &AtomicBool,
) -> bool {
    accept_ev.reset();
    let mut ov = OVERLAPPED {
        hEvent: accept_ev.handle(),
        ..Default::default()
    };
    // SAFETY: `pipe` is a freshly created overlapped named pipe and `ov` stays on stack until completion or cancellation.
    match unsafe { ConnectNamedPipe(pipe, Some(&raw mut ov)) } {
        Ok(()) => true,
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => true,
        Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
            wait_overlapped(pipe, &mut ov, accept_ev, shutdown_ev, stop).is_ok()
        }
        Err(e) if e.code() == ERROR_IO_INCOMPLETE.to_hresult() => false,
        Err(_) => false,
    }
}

fn run_pipe_loop<H: PipeHandler>(
    pipe_name: &str,
    stop: &Arc<AtomicBool>,
    shutdown_ev: &Arc<SafeEvent>,
    handler: &Arc<H>,
    client_handles: &Arc<Mutex<Vec<JoinHandle<()>>>>,
    mut ready_tx: Option<mpsc::SyncSender<Result<(), String>>>,
) {
    let wide = to_wide_null(pipe_name);
    let Ok(accept_ev) = SafeEvent::new_manual_reset() else {
        if let Some(tx) = ready_tx.take() {
            let _ = tx.try_send(Err("failed to create accept event".into()));
        }
        return;
    };

    let mut created_first = false;
    let next_conn_id = AtomicU64::new(1);

    while !stop.load(Ordering::SeqCst) {
        let pipe = match create_pipe_instance(&wide, !created_first) {
            Ok(h) => {
                created_first = true;
                h
            }
            Err(err) => {
                if !created_first {
                    if let Some(tx) = ready_tx.take() {
                        let _ = tx.try_send(Err(err.clone()));
                    }
                    return;
                }
                shutdown_ev.wait_ms(50);
                continue;
            }
        };

        if let Some(tx) = ready_tx.take() {
            let _ = tx.try_send(Ok(()));
        }

        if accept_client_overlapped(pipe, &accept_ev, shutdown_ev, stop)
            && !stop.load(Ordering::SeqCst)
        {
            let conn_id = next_conn_id.fetch_add(1, Ordering::SeqCst);
            spawn_pipe_client_worker(pipe, conn_id, stop, shutdown_ev, handler, client_handles);
        } else {
            disconnect_and_close_pipe(pipe);
        }
    }
}

#[cfg(test)]
mod tests;
