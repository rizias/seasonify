use super::*;

#[test]
fn compute_taskbar_rect_supports_all_four_dock_edges_and_autohide() {
    let bounds = DesktopRectPx::new(0, 0, 1920, 1080);

    assert_eq!(
        compute_taskbar_rect(bounds, DesktopRectPx::new(0, 0, 1920, 1032)),
        Some(DesktopRectPx::new(0, 1032, 1920, 1080))
    );
    assert_eq!(
        compute_taskbar_rect(bounds, DesktopRectPx::new(0, 48, 1920, 1080)),
        Some(DesktopRectPx::new(0, 0, 1920, 48))
    );
    assert_eq!(
        compute_taskbar_rect(bounds, DesktopRectPx::new(72, 0, 1920, 1080)),
        Some(DesktopRectPx::new(0, 0, 72, 1080))
    );
    assert_eq!(
        compute_taskbar_rect(bounds, DesktopRectPx::new(0, 0, 1848, 1080)),
        Some(DesktopRectPx::new(1848, 0, 1920, 1080))
    );
    assert_eq!(compute_taskbar_rect(bounds, bounds), None);
}

#[test]
fn topology_sig_detects_taskbar_resize_and_autohide_and_stale_move_size_clears() {
    let mut mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1_1920x1080".into()),
        friendly_name: "Monitor 1".into(),
        bounds: DesktopRectPx::new(0, 0, 1920, 1080),
        work_area: DesktopRectPx::new(0, 0, 1920, 1040),
        taskbar_rect: Some(DesktopRectPx::new(0, 1040, 1920, 1080)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let sig_docked = MonitorTopologySig::from_monitor(&mon);
    mon.work_area = mon.bounds;
    mon.taskbar_rect = None;
    let sig_autohide = MonitorTopologySig::from_monitor(&mon);
    assert_ne!(sig_docked, sig_autohide);

    LAST_MOVE_SIZE_MS.store(1_000, Ordering::Relaxed);
    IN_MOVE_SIZE.store(true, Ordering::Relaxed);
    assert!(check_and_expire_move_size(2_500));
    assert!(!check_and_expire_move_size(2_501));
    assert!(!IN_MOVE_SIZE.load(Ordering::Relaxed));
}

#[test]
fn popup_classifier_blocks_dropdowns_toolwindows_and_allows_apps_and_borderless_games() {
    let app_style = WS_CAPTION.0 | WS_THICKFRAME.0;
    assert!(!is_excluded_popup_or_shell(
        false,
        app_style,
        0,
        "Chrome_WidgetWin_1",
        false
    ));
    assert!(is_excluded_popup_or_shell(
        true,
        0,
        0,
        "HwndWrapper[Seasonify.Settings]",
        false
    ));
    assert!(is_excluded_popup_or_shell(
        false,
        app_style,
        WS_EX_TOOLWINDOW.0,
        "MyTool",
        false
    ));
    assert!(is_excluded_popup_or_shell(
        false,
        app_style,
        WS_EX_NOACTIVATE.0,
        "Notify",
        false
    ));
    assert!(is_excluded_popup_or_shell(
        false,
        app_style,
        WS_EX_TRANSPARENT.0,
        "Overlay",
        false
    ));
    assert!(is_excluded_popup_or_shell(false, 0, 0, "SmallPopup", false));
    assert!(!is_excluded_popup_or_shell(
        false,
        0,
        0,
        "UnityWndClass",
        true
    ));
    assert!(!is_excluded_popup_or_shell(true, 0, 0, "screenClass", true));
    assert!(is_excluded_popup_or_shell(false, 0, 0, "Progman", true));
    assert!(is_excluded_popup_or_shell(
        false,
        0,
        0,
        "Shell_TrayWnd",
        false
    ));
}

#[test]
fn borderless_maximized_in_work_area_does_not_false_pause_while_true_fullscreen_does() {
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1_1920x1080".into()),
        friendly_name: "Primary".into(),
        bounds: DesktopRectPx::new(0, 0, 1920, 1080),
        work_area: DesktopRectPx::new(0, 0, 1920, 1040),
        taskbar_rect: Some(DesktopRectPx::new(0, 1040, 1920, 1080)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let monitors = [mon];
    assert!(is_maximized_desktop_window(
        true,
        WS_THICKFRAME.0,
        DesktopRectPx::new(-2, 0, 1922, 1040),
        &monitors,
    ));
    assert!(!is_maximized_desktop_window(
        true,
        0,
        DesktopRectPx::new(0, 0, 1920, 1080),
        &monitors,
    ));
}
