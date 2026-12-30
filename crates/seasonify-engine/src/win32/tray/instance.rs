use super::*;

pub struct SingleInstanceGuard(HANDLE);

#[allow(unsafe_code)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a valid mutex handle returned by `CreateMutexW` and closed once on drop.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[allow(unsafe_code)]
pub fn try_acquire_engine_single_instance() -> std::io::Result<Option<SingleInstanceGuard>> {
    // SAFETY: Static UTF-16 mutex name is valid for per-session `CreateMutexW`.
    let h = unsafe { CreateMutexW(None, true, w!("Local\\Seasonify.Engine.SingleInstance")) }
        .map_err(|e| std::io::Error::other(format!("CreateMutexW failed: {e}")))?;
    // SAFETY: `GetLastError` reads the calling thread's Win32 error slot set by `CreateMutexW`.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: `h` is a duplicate mutex handle that must be closed immediately when another instance owns it.
        unsafe {
            let _ = CloseHandle(h);
        }
        return Ok(None);
    }
    Ok(Some(SingleInstanceGuard(h)))
}

#[allow(unsafe_code)]
pub fn signal_existing_settings_activate(target_pid: Option<u32>) -> bool {
    // SAFETY: Static UTF-16 event name is valid for `OpenEventW` with `EVENT_MODIFY_STATE`.
    let evt_res = unsafe {
        OpenEventW(
            EVENT_MODIFY_STATE,
            false,
            w!("Local\\Seasonify.Settings.Activate"),
        )
    };
    let Ok(evt) = evt_res else {
        return false;
    };
    // SAFETY: `evt` was just opened by `OpenEventW`, signaled via `SetEvent`, and closed once.
    unsafe {
        let _ = AllowSetForegroundWindow(target_pid.unwrap_or(ASFW_ANY));
        let _ = SetEvent(evt);
        let _ = CloseHandle(evt);
    }
    true
}

#[allow(unsafe_code)]
pub fn signal_existing_settings_close() -> bool {
    // SAFETY: Static UTF-16 event name is valid for `OpenEventW` with `EVENT_MODIFY_STATE`.
    let evt_res = unsafe {
        OpenEventW(
            EVENT_MODIFY_STATE,
            false,
            w!("Local\\Seasonify.Settings.Close"),
        )
    };
    let Ok(evt) = evt_res else {
        return false;
    };
    // SAFETY: `evt` was just opened by `OpenEventW`, signaled via `SetEvent`, and closed once.
    unsafe {
        let _ = SetEvent(evt);
        let _ = CloseHandle(evt);
    }
    true
}

pub struct HighResWaitTimer {
    handle: Option<HANDLE>,
}

impl HighResWaitTimer {
    #[allow(unsafe_code)]
    pub fn new() -> Self {
        const TIMER_ALL_ACCESS: u32 = 0x001F_0003;
        // SAFETY: Creates an anonymous high-resolution waitable timer (or standard timer fallback) owned by `Self`.
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
            .or_else(|_| CreateWaitableTimerW(None, false, None))
            .ok()
        };
        Self { handle }
    }

    #[allow(unsafe_code)]
    pub fn wait_or_messages(&self, dur: Duration) {
        if dur.is_zero() {
            return;
        }
        if let Some(h) = self.handle {
            let due_100ns = -((dur.as_nanos() / 100).max(1).min(i64::MAX as u128) as i64);
            // SAFETY: `h` is a valid waitable timer handle and `due_100ns` is a valid stack `i64`.
            let set_ok =
                unsafe { SetWaitableTimer(h, &raw const due_100ns, 0, None, None, false) }.is_ok();
            if set_ok {
                // SAFETY: `[h]` contains one valid waitable timer handle; waits alertably on thread message queue too.
                unsafe {
                    let _ = MsgWaitForMultipleObjectsEx(
                        Some(&[h]),
                        INFINITE,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
                return;
            }
        }
        let wait_ms = (dur.as_millis() as u32).clamp(1, 33);
        wait_for_messages_or_timeout(wait_ms);
    }
}

impl Default for HighResWaitTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(unsafe_code)]
impl Drop for HighResWaitTimer {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            // SAFETY: `h` was created by `CreateWaitableTimer*` and is closed once on drop.
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

#[allow(unsafe_code)]
pub fn wait_for_messages_or_timeout(timeout_ms: u32) {
    if timeout_ms == 0 {
        return;
    }
    // SAFETY: Passing `None` handle slice waits purely on the calling thread's Win32 input queue up to `timeout_ms`.
    unsafe {
        let _ = MsgWaitForMultipleObjectsEx(None, timeout_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayPumpResult {
    Continue,
    LeftClick,
    RightClick,
    ExitRequested,
}

#[allow(unsafe_code)]
pub fn pump_messages() -> TrayPumpResult {
    let mut msg = MSG::default();
    let mut processed = 0u32;
    while processed < 64 {
        // SAFETY: `msg` is a valid stack `MSG` struct drained from the calling thread's message queue.
        let has_msg = unsafe { PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() };
        if !has_msg {
            break;
        }
        processed += 1;
        if msg.message == WM_QUIT {
            crate::log_runtime_event("WM_QUIT", &format!("wparam={}", msg.wParam.0));
            return TrayPumpResult::ExitRequested;
        }
        // SAFETY: `msg` was just dequeued by `PeekMessageW` on this thread.
        unsafe {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }

    match PENDING_TRAY_EVENT.with(|c| c.replace(0)) {
        WM_LBUTTONUP => TrayPumpResult::LeftClick,
        WM_RBUTTONUP => TrayPumpResult::RightClick,
        _ => TrayPumpResult::Continue,
    }
}

#[allow(unsafe_code)]
pub(super) unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tb_msg = TASKBAR_CREATED_MSG.with(std::cell::Cell::get);
    if tb_msg != 0 && msg == tb_msg {
        TASKBAR_RECREATED.with(|f| f.set(true));
        return LRESULT(0);
    }
    if msg == WM_CLOSE {
        return LRESULT(0);
    }
    if msg == WM_TRAY_CALLBACK {
        let ev = (lparam.0 & 0xFFFF) as u32;
        if ev == WM_LBUTTONUP || ev == WM_RBUTTONUP {
            PENDING_TRAY_EVENT.with(|c| c.set(ev));
        }
        return LRESULT(0);
    }
    // SAFETY: Forwards unhandled messages to Win32 default window procedure with OS-supplied parameters.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
