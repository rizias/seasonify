use super::*;

pub(super) struct EnumCtx<'a> {
    pub(super) fg_hwnd: HWND,
    pub(super) fg_root: HWND,
    pub(super) own_pid: u32,
    pub(super) monitors: &'a [MonitorState],
    pub(super) own_overlays: &'a HashSet<usize>,
    pub(super) generations: &'a mut HashMap<usize, (u32, u32)>,
    pub(super) next_generation: &'a mut u32,
    pub(super) seen: HashSet<usize>,
    pub(super) out: Vec<WindowSurface>,
}

#[allow(unsafe_code)]
pub(super) unsafe extern "system" fn enum_win_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the exclusive `&mut EnumCtx` stack pointer passed into synchronous `EnumWindows`.
    let ctx = unsafe { &mut *(lparam.0 as *mut EnumCtx<'_>) };
    inspect_enumerated_window(ctx, hwnd);
    BOOL(1)
}

#[allow(unsafe_code)]
fn query_visible_dwm_frame(hwnd: HWND) -> Option<DesktopRectPx> {
    let mut cloaked: u32 = 0;
    // SAFETY: `cloaked` is a stack `u32` matching `sizeof(u32)` for `DWMWA_CLOAKED`.
    let _ = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if cloaked != 0 {
        return None;
    }

    let mut rect = RECT::default();
    // SAFETY: `rect` is a stack `RECT` matching `sizeof(RECT)` for `DWMWA_EXTENDED_FRAME_BOUNDS`.
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
    };
    if !dwm_ok {
        // SAFETY: Falls back to `GetWindowRect` writing into stack `rect` if DWM bounds are unavailable.
        let win_rect_ok = unsafe { GetWindowRect(hwnd, &raw mut rect).is_ok() };
        if !win_rect_ok {
            return None;
        }
    }

    let frame = DesktopRectPx::new(rect.left, rect.top, rect.right, rect.bottom);
    if frame.width() < 80 || frame.height() < 40 {
        return None;
    }
    Some(frame)
}

#[allow(unsafe_code)]
fn read_window_class(hwnd: HWND) -> String {
    let mut class_buf = [0u16; 64];
    // SAFETY: `class_buf` is a writable 64-`u16` stack buffer; `GetClassNameW` returns the written UTF-16 count `< 64`.
    let raw_class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    let class_len = (raw_class_len.max(0) as usize).min(class_buf.len());
    String::from_utf16_lossy(&class_buf[..class_len])
}

#[allow(unsafe_code)]
pub(super) fn inspect_enumerated_window(ctx: &mut EnumCtx<'_>, hwnd: HWND) {
    let raw = hwnd.0 as usize;
    if ctx.own_overlays.contains(&raw) {
        return;
    }
    // SAFETY: Queries standard Win32 window state (`IsWindowVisible`, `IsIconic`, `GetWindow`, `GetWindowLongW`) for `hwnd`.
    let (visible, minimized, has_owner, style, ex_style) = unsafe {
        let vis = IsWindowVisible(hwnd).as_bool();
        let min = vis && IsIconic(hwnd).as_bool();
        let owner = GetWindow(hwnd, GW_OWNER).is_ok_and(|h| !h.0.is_null());
        let st = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        (vis, min, owner, st, ex)
    };
    if !visible || minimized {
        return;
    }

    if (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0)) != 0
        || (has_owner && hwnd != ctx.fg_hwnd)
    {
        return;
    }

    let class_name = read_window_class(hwnd);
    if is_shell_or_helper_class(class_name.as_str()) {
        return;
    }

    let Some(frame) = query_visible_dwm_frame(hwnd) else {
        return;
    };

    let mut pid = 0u32;
    // SAFETY: `pid` is a valid stack `u32` out-pointer for `GetWindowThreadProcessId` and `IsZoomed` queries window state.
    let is_zoomed = unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
        IsZoomed(hwnd).as_bool()
    };
    if pid == ctx.own_pid && class_name.starts_with("Seasonify") {
        return;
    }

    let covers_any_monitor = ctx.monitors.iter().any(|m| frame.covers(&m.bounds, 2));
    let is_borderless_fg = (hwnd == ctx.fg_hwnd || hwnd == ctx.fg_root)
        && !has_owner
        && frame.width() >= 200
        && frame.height() >= 120
        && (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0)) == 0;
    let is_shell_desktop = !is_borderless_fg
        && is_excluded_popup_or_shell(
            has_owner,
            style,
            ex_style,
            class_name.as_str(),
            covers_any_monitor,
        );

    ctx.seen.insert(raw);
    let generation = match ctx.generations.get_mut(&raw) {
        Some(entry) if entry.1 == pid => entry.0,
        _ => {
            let g = *ctx.next_generation;
            *ctx.next_generation = ctx.next_generation.saturating_add(1);
            ctx.generations.insert(raw, (g, pid));
            g
        }
    };

    ctx.out.push(WindowSurface {
        id: WindowInstanceId {
            token: raw as u64,
            generation,
        },
        geometry: WindowGeometry {
            visible_frame: frame,
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop,
        is_cloaked: false,
        is_minimized: false,
        is_foreground: hwnd == ctx.fg_hwnd || hwnd == ctx.fg_root,
        is_maximized_with_chrome: is_maximized_desktop_window(
            is_zoomed,
            style,
            frame,
            ctx.monitors,
        ),
    });
}
