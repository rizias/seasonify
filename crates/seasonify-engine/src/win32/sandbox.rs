mod draw;
use draw::{draw_frame_over_backdrop, draw_sandbox_desktop, make_sandbox_win};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use seasonify_core::{
    AppPreferences, CategorySelection, ClimateMode, ColorRgba, ContentRegistry, CursorSample,
    DecodedAtlas, DesktopObservation, DesktopPointPx, DesktopRectPx, DisplayKey, Dpi, DrawTarget,
    EditablePreset, EntityCategory, FixedTick, MonitorInstanceId, MonitorState,
    OverlayWindowPolicy, PresetDefinition, ScenePainter, SimInput, SimulationWorld,
    SpriteDrawParams, SurfaceKey, WindowGeometry, WindowInstanceId, WindowSurface,
    WinterScenePainter,
};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_G, VK_P};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GWL_EXSTYLE, GetWindowLongW, IDC_ARROW, LoadCursorW, MSG, PM_REMOVE,
    PeekMessageW, PostQuitMessage, RegisterClassW, SW_SHOW, ShowWindow, TranslateMessage,
    WINDOW_EX_STYLE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WNDCLASSW,
    WS_CAPTION, WS_EX_TOPMOST, WS_MINIMIZEBOX, WS_SYSMENU, WS_VISIBLE,
};
use windows::core::{Error, Result, w};

use super::d2d::{D2DSurface, GpuContext};

const SANDBOX_W: i32 = 960;
const SANDBOX_H: i32 = 540;
const TASKBAR_Y: i32 = 500;

struct OwnedSandboxHwnd(HWND);

#[allow(unsafe_code)]
impl Drop for OwnedSandboxHwnd {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was created on this thread by `CreateWindowExW`; `DestroyWindow` safely ignores an already-closed window.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

struct SandboxInputState {
    cursor_x: i32,
    cursor_y: i32,
    dragging_win: Option<(usize, i32, i32)>,
    win_rects: [DesktopRectPx; 2],
    toggle_garlands: bool,
    toggle_pause: bool,
    quit_requested: bool,
}

impl Default for SandboxInputState {
    fn default() -> Self {
        Self {
            cursor_x: 340,
            cursor_y: 120,
            dragging_win: None,
            win_rects: [
                DesktopRectPx::new(90, 110, 470, 355),
                DesktopRectPx::new(410, 210, 820, 445),
            ],
            toggle_garlands: false,
            toggle_pause: false,
            quit_requested: false,
        }
    }
}

thread_local! {
    static SANDBOX_INPUT: RefCell<SandboxInputState> = RefCell::new(SandboxInputState::default());
}

fn handle_sandbox_mouse_move(x: i32, y: i32) {
    SANDBOX_INPUT.with(|cell| {
        let mut state = cell.borrow_mut();
        state.cursor_x = x;
        state.cursor_y = y;
        if let Some((idx, ox, oy)) = state.dragging_win {
            let width = state.win_rects[idx].width() as i32;
            let height = state.win_rects[idx].height() as i32;
            let nx = (x - ox).clamp(10, SANDBOX_W - width - 10);
            let ny = (y - oy).clamp(24, TASKBAR_Y - 40);
            state.win_rects[idx] = DesktopRectPx::new(nx, ny, nx + width, ny + height);
        }
    });
}

fn handle_sandbox_mouse_down(x: i32, y: i32) {
    SANDBOX_INPUT.with(|cell| {
        let mut s = cell.borrow_mut();
        for idx in [0usize, 1usize] {
            let r = s.win_rects[idx];
            if x >= r.left && x < r.right && y >= r.top && y < r.top + 36 {
                s.dragging_win = Some((idx, x - r.left, y - r.top));
                break;
            }
        }
    });
}

fn handle_sandbox_key_down(vk: u16) {
    SANDBOX_INPUT.with(|cell| {
        let mut s = cell.borrow_mut();
        if vk == VK_ESCAPE.0 {
            s.quit_requested = true;
        } else if vk == VK_G.0 {
            s.toggle_garlands = true;
        } else if vk == VK_P.0 {
            s.toggle_pause = true;
        }
    });
}

#[allow(unsafe_code)]
unsafe extern "system" fn sandbox_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DESTROY => {
            SANDBOX_INPUT.with(|s| s.borrow_mut().quit_requested = true);
            // SAFETY: Posts `WM_QUIT` to the calling UI thread's message loop on window destruction.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = i32::from((lparam.0 & 0xFFFF) as i16);
            let y = i32::from(((lparam.0 >> 16) & 0xFFFF) as i16);
            handle_sandbox_mouse_move(x, y);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = i32::from((lparam.0 & 0xFFFF) as i16);
            let y = i32::from(((lparam.0 >> 16) & 0xFFFF) as i16);
            handle_sandbox_mouse_down(x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            SANDBOX_INPUT.with(|s| s.borrow_mut().dragging_win = None);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            handle_sandbox_key_down(wparam.0 as u16);
            LRESULT(0)
        }
        // SAFETY: Delegates unhandled Win32 window messages to `DefWindowProcW`.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[allow(unsafe_code)]
fn create_sandbox_window() -> Result<OwnedSandboxHwnd> {
    // SAFETY: Requests Per-Monitor V2 DPI awareness for crisp sandbox rendering; safe if already active.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let policy = OverlayWindowPolicy::sandbox_window();
    debug_assert!(!policy.topmost);

    // SAFETY: Queries current process `HMODULE` and standard `IDC_ARROW` system cursor.
    let (hinstance, cursor) = unsafe { (GetModuleHandleW(None)?, LoadCursorW(None, IDC_ARROW)?) };
    let class_name = w!("SeasonifySandboxWnd");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(sandbox_wndproc),
        hInstance: hinstance.into(),
        hCursor: cursor,
        lpszClassName: class_name,
        ..Default::default()
    };
    // SAFETY: Registers static window class `"SeasonifySandboxWnd"` with valid `sandbox_wndproc`.
    unsafe {
        let _ = RegisterClassW(&raw const wc);
    }

    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE;
    let ex_style = WINDOW_EX_STYLE(0);
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: SANDBOX_W,
        bottom: SANDBOX_H,
    };
    // SAFETY: `rc` is a valid stack `RECT` adjusted in-place for standard window chrome.
    unsafe {
        AdjustWindowRectEx(&raw mut rc, style, false, ex_style)?;
    }

    // SAFETY: Creates a non-topmost titled application window owned by `OwnedSandboxHwnd` immediately.
    let created_hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_name,
            w!(
                "Seasonify Sandbox (Drag windows | Sweep icicles | G=Garlands | P=Pause | Esc=Exit)"
            ),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rc.right - rc.left,
            rc.bottom - rc.top,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    };
    let owned = OwnedSandboxHwnd(created_hwnd);

    // SAFETY: `owned.0` is a valid `HWND` created above.
    let actual_ex = unsafe { GetWindowLongW(owned.0, GWL_EXSTYLE) as u32 };
    if (actual_ex & WS_EX_TOPMOST.0) != 0 {
        return Err(Error::new(
            E_FAIL,
            "sandbox window MUST NOT be WS_EX_TOPMOST",
        ));
    }

    // SAFETY: Displays the validated non-topmost sandbox window.
    unsafe {
        let _ = ShowWindow(owned.0, SW_SHOW);
    }
    Ok(owned)
}

fn load_preview_pack_registry(
    pack_path: &Path,
) -> std::result::Result<(ContentRegistry, Option<String>), String> {
    if pack_path.is_dir() {
        let (reg, _) = ContentRegistry::load_with_dir(pack_path);
        return Ok((reg, None));
    }
    let (registry, pack_id) = ContentRegistry::load_preview_file(pack_path)?;
    Ok((registry, Some(pack_id)))
}

fn configure_preview_pack(
    pack_path: &Path,
    scene: &mut EditablePreset,
) -> std::result::Result<Arc<ContentRegistry>, String> {
    let (reg, target_pack_id) = load_preview_pack_registry(pack_path)?;
    scene.climate_mode = ClimateMode::Sandbox;
    scene.layers.micro_events = true;

    let mut by_category: BTreeMap<EntityCategory, Vec<String>> = BTreeMap::new();
    for ent in reg.entities() {
        let matches_pack = match &target_pack_id {
            Some(pid) => ent.pack_id == *pid,
            None => !ent.pack_id.starts_with("builtin-"),
        };
        if !matches_pack {
            continue;
        }
        if scene.pinned_out_of_season.len() < 32 && !scene.pinned_out_of_season.contains(&ent.id) {
            scene.pinned_out_of_season.push(ent.id.clone());
        }
        let ids = by_category.entry(ent.category).or_default();
        if ids.len() < 32 && !ids.contains(&ent.id) {
            ids.push(ent.id.clone());
        }
    }

    for (cat, ids) in by_category {
        if cat == EntityCategory::Bird {
            scene.enabled_creatures.clone_from(&ids);
            scene.bird_count = scene.bird_count.max((ids.len() as u8).clamp(1, 25));
            scene.layers.titmouse_at_cursor = true;
        } else if cat == EntityCategory::Flora {
            scene.layers.flora_growth = true;
            scene.layers.spruce_tree = true;
        } else if cat == EntityCategory::Vehicle {
            scene.layers.taskbar_cleaner = true;
        }
        scene
            .category_selections
            .insert(cat, CategorySelection::Only { ids });
    }

    Ok(Arc::new(reg))
}

fn seed_sandbox_drifts(world: &mut SimulationWorld, mon_id: MonitorInstanceId) {
    world.seed_drift_for_test(
        mon_id,
        SurfaceKey::Window {
            id: WindowInstanceId {
                token: 1,
                generation: 1,
            },
        },
        90.0,
        110.0,
        380.0,
        7.5,
    );
    world.seed_drift_for_test(
        mon_id,
        SurfaceKey::Window {
            id: WindowInstanceId {
                token: 2,
                generation: 1,
            },
        },
        410.0,
        210.0,
        410.0,
        7.0,
    );
}

#[allow(unsafe_code)]
fn drain_sandbox_messages() {
    let mut msg = MSG::default();
    loop {
        // SAFETY: Peeks and removes one pending thread Win32 message into stack `msg`.
        let has_msg = unsafe { PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() };
        if !has_msg {
            break;
        }
        // SAFETY: Translates and dispatches the message just dequeued on this thread.
        unsafe {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }
}

fn sample_sandbox_input(
    start: Instant,
    prefs: &mut AppPreferences,
    scene: &mut EditablePreset,
) -> ([DesktopRectPx; 2], CursorSample, bool) {
    SANDBOX_INPUT.with(|cell| {
        let mut s = cell.borrow_mut();
        if s.toggle_garlands {
            scene.layers.holiday_garlands = !scene.layers.holiday_garlands;
            s.toggle_garlands = false;
        }
        if s.toggle_pause {
            prefs.user_paused = !prefs.user_paused;
            s.toggle_pause = false;
        }
        (
            s.win_rects,
            CursorSample {
                pos: DesktopPointPx {
                    x: s.cursor_x,
                    y: s.cursor_y,
                },
                observed_ms: start.elapsed().as_millis() as u64,
            },
            s.quit_requested,
        )
    })
}

pub fn run_sandbox(watchdog: Option<Duration>, preview_pack: Option<&Path>) -> Result<()> {
    SANDBOX_INPUT.with(|s| *s.borrow_mut() = SandboxInputState::default());

    let mut world = SimulationWorld::new(2026);
    let mut painter = WinterScenePainter::new();
    let mut prefs = AppPreferences::default();
    let mut scene = PresetDefinition::new_year().spec;
    if let Some(pack_path) = preview_pack {
        let reg =
            configure_preview_pack(pack_path, &mut scene).map_err(|msg| Error::new(E_FAIL, msg))?;
        world.set_content_registry(reg);
    }

    let owned_hwnd = create_sandbox_window()?;
    let gpu = GpuContext::new(false)?;
    let mut surface = gpu.create_hwnd_surface(owned_hwnd.0, SANDBOX_W as u32, SANDBOX_H as u32)?;

    let mon_id = MonitorInstanceId(1);
    let monitor = MonitorState {
        id: mon_id,
        display_key: DisplayKey("SANDBOX-1".into()),
        friendly_name: "Sandbox 960x540".into(),
        bounds: DesktopRectPx::new(0, 0, SANDBOX_W, SANDBOX_H),
        work_area: DesktopRectPx::new(0, 0, SANDBOX_W, TASKBAR_Y),
        taskbar_rect: Some(DesktopRectPx::new(0, TASKBAR_Y, SANDBOX_W, SANDBOX_H)),
        dpi: Dpi::default(),
    };
    seed_sandbox_drifts(&mut world, mon_id);

    let start = Instant::now();
    let mut tick_idx = 0u64;
    let mut frames = Vec::new();
    loop {
        drain_sandbox_messages();
        let (rects, cursor, should_quit) = sample_sandbox_input(start, &mut prefs, &mut scene);
        if should_quit || watchdog.is_some_and(|limit| start.elapsed() >= limit) {
            break;
        }

        tick_idx += 1;
        let obs = DesktopObservation {
            seq: tick_idx,
            topology_epoch: 1,
            monitors: vec![monitor.clone()],
            windows_front_to_back: vec![
                make_sandbox_win(1, rects[0], true),
                make_sandbox_win(2, rects[1], false),
            ],
            cursor: Some(cursor),
        };
        world.step_into(
            FixedTick {
                tick_index: tick_idx,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );

        surface.begin_draw();
        draw_sandbox_desktop(&mut surface, &rects);
        if let Some(frame) = frames.first() {
            draw_frame_over_backdrop(&mut painter, frame, &mut surface);
        }
        if surface.end_draw_and_present(true).is_err() {
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    drop(owned_hwnd);
    SANDBOX_INPUT.with(|s| *s.borrow_mut() = SandboxInputState::default());
    Ok(())
}

#[cfg(test)]
mod tests;
