mod window_enum;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;
use window_enum::EnumCtx;

use seasonify_core::{
    CursorSample, DesktopObservation, DesktopPointPx, DesktopRectPx, DisplayKey, Dpi,
    MonitorInstanceId, MonitorState, WindowGeometry, WindowInstanceId, WindowSurface,
    WindowTracker, traits::TrackError,
};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART, EnumWindows,
    GA_ROOT, GA_ROOTOWNER, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, WINEVENT_OUTOFCONTEXT,
    WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_THICKFRAME,
};
use windows::core::BOOL;

const MOVE_SIZE_STALE_TIMEOUT_MS: u64 = 1_500;

static TRACKER_EPOCH: OnceLock<Instant> = OnceLock::new();
static WINDOW_EVENTS_DIRTY: AtomicBool = AtomicBool::new(true);
static FOREGROUND_EVENT_DIRTY: AtomicBool = AtomicBool::new(true);
static IN_MOVE_SIZE: AtomicBool = AtomicBool::new(false);
static LAST_MOVE_SIZE_MS: AtomicU64 = AtomicU64::new(0);

fn tracker_elapsed_ms() -> u64 {
    let epoch = TRACKER_EPOCH.get_or_init(Instant::now);
    (epoch.elapsed().as_millis() as u64).saturating_add(1)
}

fn check_and_expire_move_size(now_ms: u64) -> bool {
    if !IN_MOVE_SIZE.load(Ordering::Relaxed) {
        return false;
    }
    let last_ms = LAST_MOVE_SIZE_MS.load(Ordering::Relaxed);
    if now_ms.saturating_sub(last_ms) > MOVE_SIZE_STALE_TIMEOUT_MS {
        IN_MOVE_SIZE.store(false, Ordering::Relaxed);
        return false;
    }
    true
}

#[allow(unsafe_code)]
unsafe extern "system" fn win_event_callback(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _time: u32,
) {
    match event {
        EVENT_SYSTEM_FOREGROUND => {
            FOREGROUND_EVENT_DIRTY.store(true, Ordering::Relaxed);
            WINDOW_EVENTS_DIRTY.store(true, Ordering::Relaxed);
        }
        EVENT_SYSTEM_MOVESIZESTART => {
            LAST_MOVE_SIZE_MS.store(tracker_elapsed_ms(), Ordering::Relaxed);
            IN_MOVE_SIZE.store(true, Ordering::Relaxed);
            WINDOW_EVENTS_DIRTY.store(true, Ordering::Relaxed);
        }
        EVENT_SYSTEM_MOVESIZEEND => {
            IN_MOVE_SIZE.store(false, Ordering::Relaxed);
            WINDOW_EVENTS_DIRTY.store(true, Ordering::Relaxed);
        }
        _ if id_object == 0 && !hwnd.is_invalid() => {
            if event == EVENT_OBJECT_LOCATIONCHANGE && IN_MOVE_SIZE.load(Ordering::Relaxed) {
                LAST_MOVE_SIZE_MS.store(tracker_elapsed_ms(), Ordering::Relaxed);
            }
            // SAFETY: `hwnd` was checked non-invalid; `GetAncestor` and `IsWindowVisible` safely handle stale HWNDs.
            let should_dirty = unsafe {
                GetAncestor(hwnd, GA_ROOT) == hwnd
                    && (event == EVENT_OBJECT_HIDE
                        || event == EVENT_OBJECT_DESTROY
                        || IsWindowVisible(hwnd).as_bool())
            };
            if should_dirty {
                WINDOW_EVENTS_DIRTY.store(true, Ordering::Relaxed);
            }
        }
        _ => {}
    }
}

pub fn compute_taskbar_rect(
    bounds: DesktopRectPx,
    work_area: DesktopRectPx,
) -> Option<DesktopRectPx> {
    if work_area.bottom < bounds.bottom {
        Some(DesktopRectPx::new(
            bounds.left,
            work_area.bottom,
            bounds.right,
            bounds.bottom,
        ))
    } else if work_area.top > bounds.top {
        Some(DesktopRectPx::new(
            bounds.left,
            bounds.top,
            bounds.right,
            work_area.top,
        ))
    } else if work_area.left > bounds.left {
        Some(DesktopRectPx::new(
            bounds.left,
            bounds.top,
            work_area.left,
            bounds.bottom,
        ))
    } else if work_area.right < bounds.right {
        Some(DesktopRectPx::new(
            work_area.right,
            bounds.top,
            bounds.right,
            bounds.bottom,
        ))
    } else {
        None
    }
}

fn is_shell_or_helper_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "ApplicationFrameInputSinkWindow"
            | "#32768"
            | "ComboLBox"
            | "tooltips_class32"
            | "SeasonifyOverlayWnd"
            | "SeasonifyTrayHostWnd"
    )
}

pub fn is_maximized_desktop_window(
    is_zoomed: bool,
    style: u32,
    frame: DesktopRectPx,
    monitors: &[MonitorState],
) -> bool {
    const TOL: i32 = 4;
    if !is_zoomed {
        return false;
    }
    if (style & WS_CAPTION.0) != 0 {
        return true;
    }
    monitors.iter().any(|m| {
        let Some(taskbar) = m.taskbar_rect else {
            return false;
        };
        let fits_work = frame.left >= m.work_area.left - TOL
            && frame.top >= m.work_area.top - TOL
            && frame.right <= m.work_area.right + TOL
            && frame.bottom <= m.work_area.bottom + TOL;
        fits_work && !frame.covers(&taskbar, 2)
    })
}

pub fn is_excluded_popup_or_shell(
    has_owner: bool,
    style: u32,
    ex_style: u32,
    class_name: &str,
    covers_any_monitor: bool,
) -> bool {
    if (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0)) != 0 {
        return true;
    }
    if has_owner && !covers_any_monitor {
        return true;
    }
    if is_shell_or_helper_class(class_name) {
        return true;
    }
    let has_chrome = (style & (WS_CAPTION.0 | WS_THICKFRAME.0)) != 0;
    !has_chrome && !covers_any_monitor
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MonitorTopologySig {
    display_key: String,
    bounds: DesktopRectPx,
    work_area: DesktopRectPx,
    taskbar_rect: Option<DesktopRectPx>,
    dpi: Dpi,
}

impl MonitorTopologySig {
    fn from_monitor(m: &MonitorState) -> Self {
        Self {
            display_key: m.display_key.0.clone(),
            bounds: m.bounds,
            work_area: m.work_area,
            taskbar_rect: m.taskbar_rect,
            dpi: m.dpi,
        }
    }
}

pub struct Win32WindowTracker {
    hooks: Vec<HWINEVENTHOOK>,
    own_overlay_hwnds: HashSet<usize>,
    hwnd_generations: HashMap<usize, (u32, u32)>,
    next_generation: u32,
    topology_epoch: u64,
    last_topology_sig: Vec<MonitorTopologySig>,
    cached_monitors: Vec<MonitorState>,
    last_monitors_at: Option<Instant>,
    seq: u64,
    started_at: Instant,
}

impl Win32WindowTracker {
    #[allow(unsafe_code)]
    pub fn new() -> Self {
        let _ = TRACKER_EPOCH.get_or_init(Instant::now);
        // SAFETY: Requests Per-Monitor V2 DPI awareness before monitor/window queries; benign error if already set.
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

        let mut hooks = Vec::new();
        for (min_ev, max_ev) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW),
            (EVENT_OBJECT_HIDE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        ] {
            // SAFETY: `WINEVENT_OUTOFCONTEXT` registers an in-process message-queue callback without DLL injection.
            let h = unsafe {
                SetWinEventHook(
                    min_ev,
                    max_ev,
                    None,
                    Some(win_event_callback),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if !h.is_invalid() {
                hooks.push(h);
            }
        }

        Self {
            hooks,
            own_overlay_hwnds: HashSet::new(),
            hwnd_generations: HashMap::new(),
            next_generation: 1,
            topology_epoch: 1,
            last_topology_sig: Vec::new(),
            cached_monitors: Vec::new(),
            last_monitors_at: None,
            seq: 0,
            started_at: Instant::now(),
        }
    }

    pub fn set_own_overlay_hwnds(&mut self, hwnds: impl IntoIterator<Item = HWND>) {
        self.own_overlay_hwnds.clear();
        for h in hwnds {
            self.own_overlay_hwnds.insert(h.0 as usize);
        }
    }

    pub fn take_dirty_flag() -> bool {
        WINDOW_EVENTS_DIRTY.swap(false, Ordering::Relaxed)
    }

    pub fn take_foreground_dirty() -> bool {
        FOREGROUND_EVENT_DIRTY.swap(false, Ordering::Relaxed)
    }

    pub fn is_in_move_size() -> bool {
        check_and_expire_move_size(tracker_elapsed_ms())
    }

    #[allow(unsafe_code)]
    pub fn refresh_cursor_only(&mut self, obs: &mut DesktopObservation) {
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack `POINT` out-parameter written by `GetCursorPos`.
        if unsafe { GetCursorPos(&raw mut pt) }.is_ok() {
            obs.cursor = Some(CursorSample {
                pos: DesktopPointPx { x: pt.x, y: pt.y },
                observed_ms: self.started_at.elapsed().as_millis() as u64,
            });
        }
    }

    #[allow(unsafe_code)]
    pub fn is_on_battery() -> bool {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid stack `SYSTEM_POWER_STATUS` out-parameter.
        if unsafe { GetSystemPowerStatus(&raw mut status) }.is_ok() {
            return status.ACLineStatus == 0;
        }
        false
    }

    #[allow(unsafe_code)]
    fn enumerate_monitors(&mut self) -> Vec<MonitorState> {
        let mut raw_monitors: Vec<MonitorState> = Vec::new();
        let ptr = (&raw mut raw_monitors) as isize;
        // SAFETY: `EnumDisplayMonitors` synchronously invokes `enum_mon_proc` on this thread while `raw_monitors` is exclusively borrowed via `ptr`.
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(enum_mon_proc), LPARAM(ptr)) };

        let sig: Vec<MonitorTopologySig> = raw_monitors
            .iter()
            .map(MonitorTopologySig::from_monitor)
            .collect();
        if !self.last_topology_sig.is_empty() && sig != self.last_topology_sig {
            self.topology_epoch = self.topology_epoch.saturating_add(1);
        }
        self.last_topology_sig = sig;
        raw_monitors
    }

    #[allow(unsafe_code)]
    fn enumerate_windows(&mut self, monitors: &[MonitorState]) -> Vec<WindowSurface> {
        // SAFETY: `GetForegroundWindow` and `GetAncestor` query window handles without dereferencing user pointers.
        let fg_hwnd = unsafe { GetForegroundWindow() };
        let fg_root = if fg_hwnd.0.is_null() {
            fg_hwnd
        } else {
            // SAFETY: `fg_hwnd` was just returned by `GetForegroundWindow`; `GetAncestor` safely returns NULL or an ancestor HWND.
            let root = unsafe { GetAncestor(fg_hwnd, GA_ROOTOWNER) };
            if root.0.is_null() { fg_hwnd } else { root }
        };
        let mut ctx = EnumCtx {
            fg_hwnd,
            fg_root,
            own_pid: std::process::id(),
            monitors,
            own_overlays: &self.own_overlay_hwnds,
            generations: &mut self.hwnd_generations,
            next_generation: &mut self.next_generation,
            seen: HashSet::new(),
            out: Vec::new(),
        };

        let ptr = (&raw mut ctx) as isize;
        // SAFETY: `EnumWindows` synchronously invokes `window_enum::enum_win_proc` on this thread while `ctx` lives on stack.
        let _ = unsafe { EnumWindows(Some(window_enum::enum_win_proc), LPARAM(ptr)) };
        let (seen, out) = (ctx.seen, ctx.out);
        self.hwnd_generations.retain(|k, _| seen.contains(k));
        out
    }
}

#[allow(unsafe_code)]
unsafe extern "system" fn enum_mon_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    // SAFETY: `lparam` is the exclusive `&mut Vec<MonitorState>` pointer passed to synchronous `EnumDisplayMonitors`.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<MonitorState>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info.monitorInfo.cbSize` is set to `size_of::<MONITORINFOEXW>()`, matching the `MONITORINFOEXW` layout expected by `GetMonitorInfoW`.
    let mon_ok = unsafe { GetMonitorInfoW(hmon, &raw mut info.monitorInfo).as_bool() };
    if mon_ok {
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        // SAFETY: `hmon` is supplied by `EnumDisplayMonitors`, and `dpi_x`/`dpi_y` are valid stack out-pointers.
        let _ =
            unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y) };
        let r = info.monitorInfo.rcMonitor;
        let w = info.monitorInfo.rcWork;
        let bounds = DesktopRectPx::new(r.left, r.top, r.right, r.bottom);
        let work_area = DesktopRectPx::new(w.left, w.top, w.right, w.bottom);
        let taskbar_rect = compute_taskbar_rect(bounds, work_area);

        let dev_len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..dev_len]);
        let id_num = (out.len() as u32) + 1;
        let is_primary = (info.monitorInfo.dwFlags & 1) != 0;
        let friendly_name = if is_primary {
            format!("Monitor {id_num} (Primary)")
        } else {
            format!("Monitor {id_num}")
        };
        let display_key = DisplayKey(format!(
            "{device_name}_{}x{}",
            bounds.width(),
            bounds.height()
        ));

        out.push(MonitorState {
            id: MonitorInstanceId(id_num),
            display_key,
            friendly_name,
            bounds,
            work_area,
            taskbar_rect,
            dpi: Dpi {
                x: dpi_x.max(48),
                y: dpi_y.max(48),
            },
        });
    }
    BOOL(1)
}

impl WindowTracker for Win32WindowTracker {
    #[allow(unsafe_code)]
    fn poll_observation(&mut self) -> Result<DesktopObservation, TrackError> {
        self.seq = self.seq.saturating_add(1);
        let refresh_monitors = self.cached_monitors.is_empty()
            || self
                .last_monitors_at
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2));
        if refresh_monitors {
            self.cached_monitors = self.enumerate_monitors();
            self.last_monitors_at = Some(Instant::now());
        }
        let monitors = self.cached_monitors.clone();
        let windows_front_to_back = self.enumerate_windows(&monitors);

        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack `POINT` out-parameter written by `GetCursorPos`.
        let cursor = if unsafe { GetCursorPos(&raw mut pt) }.is_ok() {
            Some(CursorSample {
                pos: DesktopPointPx { x: pt.x, y: pt.y },
                observed_ms: self.started_at.elapsed().as_millis() as u64,
            })
        } else {
            None
        };

        Ok(DesktopObservation {
            seq: self.seq,
            topology_epoch: self.topology_epoch,
            monitors,
            windows_front_to_back,
            cursor,
        })
    }
}

#[allow(unsafe_code)]
impl Drop for Win32WindowTracker {
    fn drop(&mut self) {
        for h in self.hooks.drain(..) {
            // SAFETY: Each `HWINEVENTHOOK` in `self.hooks` was registered on this thread by `SetWinEventHook` and is unhooked once.
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
    }
}

#[cfg(test)]
mod tests;
