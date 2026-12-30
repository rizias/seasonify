mod dwm;
use dwm::{apply_capture_affinity, disable_dwm_chrome, overlay_wndproc};
use std::collections::HashMap;

use seasonify_core::{
    CaptureStatus, MonitorInstanceId, MonitorState, OverlayHost, OverlayWindowPolicy, Presenter,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_EXCLUDED_FROM_PEEK,
    DWMWA_NCRENDERING_POLICY, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDPREV, GetWindow, HTTRANSPARENT,
    HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, MA_NOACTIVATE, RegisterClassW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetWindowDisplayAffinity, SetWindowPos, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WINDOW_EX_STYLE, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, Result, w};

use super::d2d::{D2DSurface, GpuContext};

struct OwnedHwnd(Option<HWND>);

impl OwnedHwnd {
    fn new(hwnd: HWND) -> Self {
        Self(Some(hwnd))
    }

    fn raw(&self) -> HWND {
        self.0.unwrap_or_default()
    }

    fn disarm(mut self) -> HWND {
        self.0.take().unwrap_or_default()
    }
}

#[allow(unsafe_code)]
impl Drop for OwnedHwnd {
    fn drop(&mut self) {
        if let Some(hwnd) = self.0.take() {
            // SAFETY: `hwnd` was created on this thread and has not been disarmed into `monitors`.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

struct MonitorOverlay {
    hwnd: HWND,
    overlay_rect: seasonify_core::DesktopRectPx,
    dpi: seasonify_core::Dpi,
    surface: D2DSurface,
    policy: OverlayWindowPolicy,
    last_capture_status: CaptureStatus,
    is_cleared_transparent: bool,
}

pub fn overlay_rect_for_monitor(mon: &MonitorState) -> seasonify_core::DesktopRectPx {
    seasonify_core::DesktopRectPx::new(
        mon.bounds.left,
        mon.bounds.top,
        mon.bounds.right,
        (mon.bounds.bottom - 1).max(mon.bounds.top + 1),
    )
}

pub struct DirectCompOverlayHost {
    gpu: GpuContext,
    gpu_epoch: u64,
    monitors: HashMap<MonitorInstanceId, MonitorOverlay>,
    last_epoch: u64,
}

impl DirectCompOverlayHost {
    #[allow(unsafe_code)]
    pub fn new() -> Result<Self> {
        // SAFETY: `GetModuleHandleW(None)` retrieves the current executable's module handle.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wndproc),
            hInstance: hinstance.into(),
            lpszClassName: w!("SeasonifyOverlayWnd"),
            ..Default::default()
        };
        // SAFETY: `wc` points to a static UTF-16 class name and valid `overlay_wndproc`.
        unsafe {
            let _ = RegisterClassW(&raw const wc);
        }

        let gpu = GpuContext::new_with_epoch(true, 1)?;
        Ok(Self {
            gpu,
            gpu_epoch: 1,
            monitors: HashMap::new(),
            last_epoch: 0,
        })
    }

    pub fn clear_atlas_cache(&self) {
        self.gpu.clear_atlas_cache();
    }

    pub fn recover_gpu(&mut self) -> Result<()> {
        self.gpu.clear_atlas_cache();
        self.destroy_all();
        self.last_epoch = 0;
        self.gpu_epoch = self.gpu_epoch.saturating_add(1);
        self.gpu = GpuContext::new_with_epoch(true, self.gpu_epoch)?;
        Ok(())
    }

    #[cfg(test)]
    pub fn gpu_epoch(&self) -> u64 {
        self.gpu_epoch
    }

    #[cfg(test)]
    pub fn cached_atlas_count(&self) -> usize {
        self.gpu.atlas_cache.borrow().len()
    }

    #[cfg(test)]
    pub fn cached_atlas_bytes(&self) -> usize {
        let cache = self.gpu.atlas_cache.borrow();
        debug_assert_eq!(cache.gpu_epoch(), self.gpu_epoch);
        cache.total_bytes()
    }

    pub fn overlay_hwnds(&self) -> Vec<HWND> {
        self.monitors.values().map(|m| m.hwnd).collect()
    }

    pub fn surface_mut(&mut self, id: MonitorInstanceId) -> Option<&mut D2DSurface> {
        self.monitors.get_mut(&id).map(|m| &mut m.surface)
    }

    #[allow(unsafe_code)]
    fn create_monitor_overlay(
        &self,
        mon: &MonitorState,
        policy: OverlayWindowPolicy,
    ) -> Result<(MonitorOverlay, CaptureStatus)> {
        // SAFETY: Queries current process `HMODULE` for `CreateWindowExW`.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let mut ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if policy.input_passthrough {
            ex |= WS_EX_TRANSPARENT;
        }
        if policy.topmost {
            ex |= WS_EX_TOPMOST;
        }
        if policy.no_activate {
            ex |= WS_EX_NOACTIVATE;
        }

        let ov_rect = overlay_rect_for_monitor(mon);
        let w = ov_rect.width().max(1) as i32;
        let h = ov_rect.height().max(1) as i32;

        // SAFETY: Registered class `"SeasonifyOverlayWnd"` and static title are valid UTF-16 literals.
        let created_hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(ex.0),
                w!("SeasonifyOverlayWnd"),
                w!("Seasonify Overlay"),
                WS_POPUP,
                ov_rect.left,
                ov_rect.top,
                w,
                h,
                None,
                None,
                Some(hinstance.into()),
                None,
            )?
        };
        let guard = OwnedHwnd::new(created_hwnd);
        let hwnd = guard.raw();

        disable_dwm_chrome(hwnd);

        let capture_status = apply_capture_affinity(hwnd, policy.exclude_from_capture);
        let mut surface = self.gpu.create_dcomp_surface(hwnd, w as u32, h as u32)?;
        surface.set_origin_offset(
            (ov_rect.left - mon.bounds.left) as f32,
            (ov_rect.top - mon.bounds.top) as f32,
        );

        let z_order = if policy.topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        // SAFETY: `hwnd` is a valid window created above; `SetWindowPos` and `ShowWindow` position it without activation.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(z_order),
                ov_rect.left,
                ov_rect.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }

        let hwnd = guard.disarm();
        Ok((
            MonitorOverlay {
                hwnd,
                overlay_rect: ov_rect,
                dpi: mon.dpi,
                surface,
                policy,
                last_capture_status: capture_status,
                is_cleared_transparent: false,
            },
            capture_status,
        ))
    }

    pub fn is_cleared_transparent(&self, monitor: MonitorInstanceId) -> bool {
        self.monitors
            .get(&monitor)
            .is_some_and(|ov| ov.is_cleared_transparent)
    }

    pub fn mark_cleared_state(&mut self, monitor: MonitorInstanceId, cleared: bool) {
        if let Some(ov) = self.monitors.get_mut(&monitor) {
            ov.is_cleared_transparent = cleared;
        }
    }

    pub fn present_monitor(&mut self, monitor: MonitorInstanceId) -> Result<()> {
        self.present_monitor_with_vsync(monitor, false)
    }

    pub fn present_monitor_with_vsync(
        &mut self,
        monitor: MonitorInstanceId,
        vsync: bool,
    ) -> Result<()> {
        if let Some(ov) = self.monitors.get_mut(&monitor) {
            ov.surface.end_draw_and_present(vsync)?;
        }
        Ok(())
    }

    pub fn commit_all(&self) -> Result<()> {
        self.gpu.commit_dcomp()
    }

    fn destroy_overlay_entry(ov: &MonitorOverlay) {
        destroy_overlay_hwnd(ov.hwnd);
    }

    pub fn destroy_all(&mut self) {
        for (_, ov) in self.monitors.drain() {
            Self::destroy_overlay_entry(&ov);
        }
    }

    pub(crate) fn refresh_topmost_order(&self) {
        let own: Vec<HWND> = self.monitors.values().map(|ov| ov.hwnd).collect();
        for ov in self.monitors.values() {
            if ov.policy.topmost {
                ensure_overlay_topmost(ov.hwnd, &own);
            }
        }
    }
}

#[allow(unsafe_code)]
fn ensure_overlay_topmost(hwnd: HWND, own: &[HWND]) {
    if hwnd.is_invalid() {
        return;
    }
    // SAFETY: Walks up to 32 sibling HWNDs above `hwnd` via `GetWindow(..., GW_HWNDPREV)` for live overlay handles owned by this host; `IsWindowVisible` queries window visibility and `SetWindowPos` restores topmost Z-order above `Shell_TrayWnd` without moving or activating.
    unsafe {
        let mut cur = hwnd;
        for _ in 0..32 {
            let Ok(prev) = GetWindow(cur, GW_HWNDPREV) else {
                break;
            };
            if prev.is_invalid() {
                break;
            }
            if !own.contains(&prev) && IsWindowVisible(prev).as_bool() {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
                );
                break;
            }
            cur = prev;
        }
    }
}

#[allow(unsafe_code)]
fn destroy_overlay_hwnd(hwnd: HWND) {
    if !hwnd.is_invalid() {
        // SAFETY: `hwnd` is an owned overlay window removed from `DirectCompOverlayHost.monitors` and destroyed once.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

impl OverlayHost for DirectCompOverlayHost {
    type Error = windows::core::Error;

    fn reconcile(
        &mut self,
        topology_epoch: u64,
        monitors: &[MonitorState],
        policy: OverlayWindowPolicy,
    ) -> Result<Vec<(MonitorInstanceId, CaptureStatus)>> {
        let desired_ids: std::collections::HashSet<MonitorInstanceId> =
            monitors.iter().map(|m| m.id).collect();

        let epoch_changed = topology_epoch != self.last_epoch;
        if epoch_changed {
            self.destroy_all();
        } else {
            let stale: Vec<MonitorInstanceId> = self
                .monitors
                .keys()
                .copied()
                .filter(|id| !desired_ids.contains(id))
                .collect();
            for id in stale {
                if let Some(ov) = self.monitors.remove(&id) {
                    Self::destroy_overlay_entry(&ov);
                }
            }
        }

        let mut statuses = Vec::with_capacity(monitors.len());
        let mut tree_changed = epoch_changed;
        for mon in monitors {
            let desired_rect = overlay_rect_for_monitor(mon);
            let needs_rebuild = match self.monitors.get(&mon.id) {
                None => true,
                Some(existing) => {
                    existing.overlay_rect != desired_rect
                        || existing.dpi != mon.dpi
                        || existing.policy.topmost != policy.topmost
                        || existing.policy.input_passthrough != policy.input_passthrough
                        || existing.policy.no_activate != policy.no_activate
                }
            };

            if needs_rebuild {
                if let Some(old) = self.monitors.remove(&mon.id) {
                    Self::destroy_overlay_entry(&old);
                }
                let (ov, status) = self.create_monitor_overlay(mon, policy)?;
                self.monitors.insert(mon.id, ov);
                statuses.push((mon.id, status));
                tree_changed = true;
            } else if let Some(existing) = self.monitors.get_mut(&mon.id) {
                let status = if existing.policy.exclude_from_capture == policy.exclude_from_capture
                {
                    existing.last_capture_status
                } else {
                    existing.policy.exclude_from_capture = policy.exclude_from_capture;
                    existing.last_capture_status =
                        apply_capture_affinity(existing.hwnd, policy.exclude_from_capture);
                    existing.last_capture_status
                };
                statuses.push((mon.id, status));
            }
        }

        if tree_changed {
            self.gpu.commit_dcomp()?;
        }
        self.refresh_topmost_order();
        self.last_epoch = topology_epoch;
        Ok(statuses)
    }
}

impl Presenter for DirectCompOverlayHost {
    type Error = windows::core::Error;

    fn present(&mut self, monitor: MonitorInstanceId) -> Result<()> {
        self.present_monitor(monitor)?;
        self.commit_all()
    }
}

impl Drop for DirectCompOverlayHost {
    fn drop(&mut self) {
        self.destroy_all();
    }
}

#[allow(unsafe_code)]
#[cfg(test)]
mod tests;
