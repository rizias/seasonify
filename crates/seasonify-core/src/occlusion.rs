use crate::geometry::{MonitorState, SurfaceKey, VisibleSupport, WindowSurface};

const MIN_VISIBLE_LEDGE_PX: i32 = 12;

pub fn ground_baseline_for_monitor(monitor: &MonitorState) -> (SurfaceKey, i32, i32, i32) {
    let mon = monitor.bounds;
    let dpi_scale = (monitor.dpi.x as f32 / 96.0).max(0.5);
    let min_headroom = (48.0 * dpi_scale) as i32;
    match monitor.taskbar_rect {
        Some(tb)
            if !tb.is_empty()
                && tb.top >= mon.top + min_headroom
                && tb.width() >= (mon.width() / 2) =>
        {
            (
                SurfaceKey::Taskbar {
                    monitor: monitor.id,
                },
                tb.top.clamp(mon.top + min_headroom, mon.bottom),
                tb.left.max(mon.left),
                tb.right.min(mon.right),
            )
        }
        _ => {
            let bottom_y = if monitor.work_area.is_empty() {
                (mon.bottom - 2).max(mon.top)
            } else {
                (monitor.work_area.bottom.min(mon.bottom) - 2).max(mon.top + min_headroom)
            };
            (
                SurfaceKey::MonitorBottomEdge {
                    monitor: monitor.id,
                },
                bottom_y,
                mon.left,
                mon.right,
            )
        }
    }
}

pub fn compute_visible_ledges(
    monitor: &MonitorState,
    windows_front_to_back: &[WindowSurface],
    include_windows: bool,
    include_taskbar: bool,
) -> Vec<VisibleSupport> {
    let mut supports = Vec::new();
    append_visible_ledges(
        monitor,
        windows_front_to_back,
        include_windows,
        include_taskbar,
        &mut supports,
        &mut Vec::new(),
    );
    supports
}

pub(crate) fn append_visible_ledges(
    monitor: &MonitorState,
    windows: &[WindowSurface],
    include_windows: bool,
    include_taskbar: bool,
    supports: &mut Vec<VisibleSupport>,
    covered: &mut Vec<(i32, i32)>,
) {
    let mon = monitor.bounds;
    if mon.is_empty() {
        return;
    }
    let mut append =
        |surface, y: i32, left: i32, right: i32, higher: &[WindowSurface], tolerance: i32| {
            if right - left < MIN_VISIBLE_LEDGE_PX {
                return;
            }
            covered.clear();
            covered.extend(
                higher
                    .iter()
                    .filter(|w| w.is_participating())
                    .filter_map(|w| {
                        let r = w.geometry.visible_frame;
                        (r.top <= y
                            && r.bottom > y.saturating_add(tolerance)
                            && r.right > left
                            && r.left < right)
                            .then_some((r.left, r.right))
                    }),
            );
            covered.sort_unstable();
            let mut start = left;
            for &(x0, x1) in covered.iter().chain(std::iter::once(&(right, right))) {
                if x0 - start >= MIN_VISIBLE_LEDGE_PX {
                    supports.push(VisibleSupport {
                        surface,
                        monitor: monitor.id,
                        x_start: start,
                        x_end: x0,
                        baseline_y: y,
                    });
                }
                start = start.max(x1);
                if start >= right {
                    break;
                }
            }
        };
    if include_windows {
        for (i, win) in windows.iter().enumerate() {
            let rect = win.geometry.visible_frame;
            if win.is_participating() && rect.top > mon.top + 8 && rect.top < mon.bottom {
                append(
                    SurfaceKey::Window { id: win.id },
                    rect.top,
                    rect.left.max(mon.left),
                    rect.right.min(mon.right),
                    &windows[..i],
                    0,
                );
            }
        }
    }
    if include_taskbar {
        let (surface, y, x0, x1) = ground_baseline_for_monitor(monitor);
        append(surface, y, x0, x1, windows, 6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{
        DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, WindowGeometry, WindowInstanceId,
    };

    fn test_monitor(left: i32) -> MonitorState {
        MonitorState {
            id: MonitorInstanceId(1),
            display_key: DisplayKey("M1".into()),
            friendly_name: "M1".into(),
            bounds: DesktopRectPx::new(left, 0, left + 1920, 1080),
            work_area: DesktopRectPx::new(left, 0, left + 1920, 1040),
            taskbar_rect: Some(DesktopRectPx::new(left, 1040, left + 1920, 1080)),
            dpi: Dpi::default(),
        }
    }

    fn test_window(token: u64, rect: DesktopRectPx) -> WindowSurface {
        WindowSurface {
            id: WindowInstanceId {
                token,
                generation: 1,
            },
            geometry: WindowGeometry {
                visible_frame: rect,
                client_rect: None,
            },
            is_own_overlay: false,
            is_shell_desktop: false,
            is_cloaked: false,
            is_minimized: false,
            is_foreground: token == 1,
            is_maximized_with_chrome: false,
        }
    }

    #[test]
    fn upper_window_splits_lower_window_ledge_in_two_visible_spans() {
        let mon = test_monitor(0);
        let front = test_window(1, DesktopRectPx::new(300, 150, 600, 500));
        let back = test_window(2, DesktopRectPx::new(100, 200, 800, 600));

        let ledges = compute_visible_ledges(&mon, &[front, back], true, false);
        let back_ledges: Vec<_> = ledges
            .iter()
            .filter(|l| matches!(l.surface, SurfaceKey::Window { id } if id.token == 2))
            .collect();

        assert_eq!(back_ledges.len(), 2);
        assert_eq!((back_ledges[0].x_start, back_ledges[0].x_end), (100, 300));
        assert_eq!((back_ledges[1].x_start, back_ledges[1].x_end), (600, 800));
    }

    #[test]
    fn clips_window_ledge_cleanly_on_negative_left_monitor() {
        let mon = test_monitor(-1920);
        let spanning = test_window(1, DesktopRectPx::new(-200, 120, 400, 500));

        let ledges = compute_visible_ledges(&mon, &[spanning], true, false);
        assert_eq!(ledges.len(), 1);
        assert_eq!((ledges[0].x_start, ledges[0].x_end), (-200, 0));
    }
}
