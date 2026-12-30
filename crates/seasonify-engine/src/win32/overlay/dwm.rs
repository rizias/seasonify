use super::*;

#[allow(unsafe_code)]
pub(super) fn disable_dwm_chrome(hwnd: HWND) {
    let ncrp = DWMNCRP_DISABLED.0 as u32;
    let corners = DWMWCP_DONOTROUND.0 as u32;
    let border_none = DWMWA_COLOR_NONE;
    let disable_transitions = BOOL(1);
    let exclude_peek = BOOL(1);
    // SAFETY: Each `DwmSetWindowAttribute` call passes a valid `hwnd` and a stack value pointer matching `cbAttribute`.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            (&raw const ncrp).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corners).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const border_none).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const disable_transitions).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_EXCLUDED_FROM_PEEK,
            (&raw const exclude_peek).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
    }
}

#[allow(unsafe_code)]
pub(super) fn apply_capture_affinity(hwnd: HWND, exclude: bool) -> CaptureStatus {
    let affinity = if exclude {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    // SAFETY: `hwnd` belongs to the current process and `affinity` is a documented `WINDOW_DISPLAY_AFFINITY` flag.
    match unsafe { SetWindowDisplayAffinity(hwnd, affinity) } {
        Ok(()) => CaptureStatus::Applied,
        Err(_) if exclude => CaptureStatus::UnsupportedOs,
        Err(_) => CaptureStatus::Failed,
    }
}

#[allow(unsafe_code)]
pub(super) unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_NCCALCSIZE => LRESULT(0),
        // SAFETY: Delegates standard unhandled Win32 messages to `DefWindowProcW`.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
