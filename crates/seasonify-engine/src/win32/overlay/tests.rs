use super::*;
use seasonify_core::{DesktopRectPx, DisplayKey, Dpi, DrawTarget};
use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, SendMessageW};

#[test]
fn overlay_rect_covers_taskbar_but_stays_one_pixel_short_of_fullscreen() {
    let primary = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1".into()),
        friendly_name: "Primary 4K".into(),
        bounds: DesktopRectPx::new(0, 0, 3840, 2160),
        work_area: DesktopRectPx::new(0, 0, 3840, 2100),
        taskbar_rect: Some(DesktopRectPx::new(0, 2100, 3840, 2160)),
        dpi: Dpi { x: 120, y: 120 },
    };
    let ov1 = overlay_rect_for_monitor(&primary);
    assert_eq!(ov1, DesktopRectPx::new(0, 0, 3840, 2159));
    assert!(ov1.bottom > primary.taskbar_rect.expect("taskbar").top);
    assert_ne!(ov1, primary.bounds);

    let secondary_no_tb = MonitorState {
        id: MonitorInstanceId(2),
        display_key: DisplayKey("DISPLAY2".into()),
        friendly_name: "Secondary".into(),
        bounds: DesktopRectPx::new(-2560, 328, 0, 1408),
        work_area: DesktopRectPx::new(-2560, 328, 0, 1408),
        taskbar_rect: None,
        dpi: Dpi { x: 96, y: 96 },
    };
    let ov2 = overlay_rect_for_monitor(&secondary_no_tb);
    assert_eq!(ov2, DesktopRectPx::new(-2560, 328, 0, 1407));
    assert_ne!(ov2, secondary_no_tb.bounds);
}

#[test]
#[allow(unsafe_code)]
fn overlay_window_has_layered_transparent_and_returns_httransparent() {
    // SAFETY: Queries current test binary module handle.
    if let Ok(hinst) = unsafe { GetModuleHandleW(None) } {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wndproc),
            hInstance: hinst.into(),
            lpszClassName: w!("SeasonifyOverlayHitTest"),
            ..Default::default()
        };
        // SAFETY: Registers test-only window class with static UTF-16 name and valid `overlay_wndproc`.
        unsafe {
            let _ = RegisterClassW(&raw const wc);
        }
        // SAFETY: Creates a small hidden test popup window owned by the calling thread.
        if let Ok(hwnd) = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(
                    (WS_EX_NOREDIRECTIONBITMAP
                        | WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE)
                        .0,
                ),
                w!("SeasonifyOverlayHitTest"),
                w!("HitTest"),
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                Some(hinst.into()),
                None,
            )
        } {
            disable_dwm_chrome(hwnd);
            // SAFETY: `hwnd` is a live window on this thread; queries style, hit-test, and mouse-activate, then destroys it.
            let (ex, hit, act) = unsafe {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                let hit = SendMessageW(hwnd, WM_NCHITTEST, Some(WPARAM(0)), Some(LPARAM(0)));
                let act = SendMessageW(hwnd, WM_MOUSEACTIVATE, Some(WPARAM(0)), Some(LPARAM(0)));
                let _ = DestroyWindow(hwnd);
                (ex, hit, act)
            };
            assert_ne!(
                ex & WS_EX_NOREDIRECTIONBITMAP.0,
                0,
                "WS_EX_NOREDIRECTIONBITMAP MUST be set to prevent Win11 taskbar darkening"
            );
            assert_ne!(ex & WS_EX_LAYERED.0, 0, "WS_EX_LAYERED MUST be set");
            assert_ne!(ex & WS_EX_TRANSPARENT.0, 0, "WS_EX_TRANSPARENT MUST be set");
            assert_ne!(ex & WS_EX_NOACTIVATE.0, 0, "WS_EX_NOACTIVATE MUST be set");
            assert_eq!(hit.0, HTTRANSPARENT as isize);
            assert_eq!(act.0, MA_NOACTIVATE as isize);
        }
    }
}

#[test]
fn directcomp_host_reconciles_dual_mixed_dpi_monitors_and_tears_down_cleanly() {
    let mut host = DirectCompOverlayHost::new().expect("DirectCompOverlayHost init");
    let monitors = vec![
        MonitorState {
            id: MonitorInstanceId(1),
            display_key: DisplayKey("DISPLAY1".into()),
            friendly_name: "4K 125%".into(),
            bounds: DesktopRectPx::new(0, 0, 320, 180),
            work_area: DesktopRectPx::new(0, 0, 320, 170),
            taskbar_rect: Some(DesktopRectPx::new(0, 170, 320, 180)),
            dpi: Dpi { x: 120, y: 120 },
        },
        MonitorState {
            id: MonitorInstanceId(2),
            display_key: DisplayKey("DISPLAY2".into()),
            friendly_name: "Left 100%".into(),
            bounds: DesktopRectPx::new(-320, 40, 0, 220),
            work_area: DesktopRectPx::new(-320, 40, 0, 220),
            taskbar_rect: None,
            dpi: Dpi { x: 96, y: 96 },
        },
    ];
    let policy = OverlayWindowPolicy {
        topmost: false,
        no_activate: true,
        input_passthrough: true,
        tool_window: true,
        exclude_from_capture: true,
    };
    let statuses = host
        .reconcile(1, &monitors, policy)
        .expect("reconcile dual monitors");
    assert_eq!(statuses.len(), 2);
    assert_eq!(host.overlay_hwnds().len(), 2);
    for id in [MonitorInstanceId(1), MonitorInstanceId(2)] {
        if let Some(s) = host.surface_mut(id) {
            s.begin_draw();
            s.clear_transparent();
        }
        host.present_monitor(id).expect("present monitor");
    }
    host.destroy_all();
    assert!(host.overlay_hwnds().is_empty());
}

#[test]
fn gpu_atlas_cache_uploads_draws_and_recovers_cleanly_across_device_loss() {
    use seasonify_core::{DecodedAtlas, SpriteDrawParams, SpriteSheetId};
    use std::sync::Arc;

    let mut host = DirectCompOverlayHost::new().expect("DirectCompOverlayHost init");
    assert_eq!(host.gpu_epoch(), 1);
    assert_eq!(host.cached_atlas_count(), 0);

    let monitors = vec![MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1".into()),
        friendly_name: "Test Mon".into(),
        bounds: DesktopRectPx::new(0, 0, 128, 128),
        work_area: DesktopRectPx::new(0, 0, 128, 120),
        taskbar_rect: Some(DesktopRectPx::new(0, 120, 128, 128)),
        dpi: Dpi { x: 96, y: 96 },
    }];
    let policy = OverlayWindowPolicy {
        topmost: false,
        no_activate: true,
        input_passthrough: true,
        tool_window: true,
        exclude_from_capture: false,
    };
    host.reconcile(1, &monitors, policy).expect("reconcile");

    let mut pixels = vec![0u8; 8 * 8 * 4];
    for px in pixels.chunks_exact_mut(4) {
        px[0] = 240;
        px[1] = 200;
        px[2] = 60;
        px[3] = 255;
    }
    let Ok(atlas) = DecodedAtlas::try_new(SpriteSheetId(0), 8, 8, Arc::from(pixels)) else {
        panic!("valid atlas");
    };
    let params = SpriteDrawParams {
        tint: None,
        src_px: [0.0, 0.0, 8.0, 8.0],
        dst_px: [16.0, 16.0, 32.0, 32.0],
        rotation_rad: 0.25,
        flip_x: true,
        alpha: 1.0,
        nearest_neighbor: true,
    };

    if let Some(s) = host.surface_mut(MonitorInstanceId(1)) {
        s.begin_draw();
        s.clear_transparent();
        assert!(s.draw_sprite(&atlas, params));
    }
    host.present_monitor(MonitorInstanceId(1))
        .expect("present 1");
    assert_eq!(host.cached_atlas_count(), 1);
    assert_eq!(host.cached_atlas_bytes(), 8 * 8 * 4);

    host.recover_gpu().expect("recover_gpu");
    assert_eq!(host.gpu_epoch(), 2);
    assert_eq!(host.cached_atlas_count(), 0);
    assert_eq!(host.cached_atlas_bytes(), 0);

    host.reconcile(2, &monitors, policy)
        .expect("reconcile after recovery");
    if let Some(s) = host.surface_mut(MonitorInstanceId(1)) {
        s.begin_draw();
        s.clear_transparent();
        assert!(s.draw_sprite(&atlas, params));
    }
    host.present_monitor(MonitorInstanceId(1))
        .expect("present 2");
    assert_eq!(host.cached_atlas_count(), 1);
    host.destroy_all();
}
