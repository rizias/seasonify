mod instance;
use instance::tray_wndproc;
pub use instance::*;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use seasonify_core::{LocaleCatalog, PresetDefinition};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateMutexW, CreateWaitableTimerExW,
    CreateWaitableTimerW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, SetWaitableTimer,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, HICON,
    HMENU, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE, LoadImageW, MF_CHECKED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TrackPopupMenuEx,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_LBUTTONUP, WM_NULL,
    WM_QUIT, WM_RBUTTONUP, WNDCLASSW,
};
use windows::core::{PCWSTR, Result, w};

pub const WM_TRAY_CALLBACK: u32 = WM_APP + 42;
const TRAY_UID: u32 = 1;

const CMD_SETTINGS: u32 = 1001;
const CMD_TOGGLE_PAUSE: u32 = 1002;
const CMD_EXIT: u32 = 1003;
const CMD_PRESET_BASE: u32 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayVisualState {
    Snow,
    NewYear,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    OpenSettings,
    TogglePause,
    SwitchPreset(String),
    Exit,
}

pub struct TrayMenuModel<'a> {
    pub paused: bool,
    pub active_preset_id: &'a str,
    pub presets: &'a [PresetDefinition],
    pub locales: &'a LocaleCatalog,
    pub lang: &'a str,
}

pub struct TrayController {
    hwnd: HWND,
    current_icon: Option<HICON>,
    visual_state: TrayVisualState,
    current_tooltip: String,
    icons_dir: PathBuf,
}

impl TrayController {
    #[allow(unsafe_code)]
    pub fn new() -> Result<Self> {
        // SAFETY: `GetModuleHandleW(None)` queries the base module handle of the running executable.
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let class_name = w!("SeasonifyTrayHostWnd");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wndproc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // SAFETY: `wc` references a static window class name and valid `extern "system"` `tray_wndproc`.
        unsafe {
            let _ = RegisterClassW(&raw const wc);
        }

        // SAFETY: Creates a zero-sized hidden message-receiving window owned by this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("Seasonify Tray"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance.into()),
                None,
            )?
        };

        // SAFETY: Static UTF-16 `"TaskbarCreated"` literal is valid for `RegisterWindowMessageW`.
        let taskbar_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        TASKBAR_CREATED_MSG.with(|m| m.set(taskbar_msg));

        let icons_dir = resolve_icons_dir();
        let initial_icon = load_tray_icon(&icons_dir, TrayVisualState::Snow);
        let initial_tooltip = "Seasonify".to_string();
        let nid = build_nid(hwnd, initial_icon, &initial_tooltip);
        // SAFETY: `nid` is a fully initialized `NOTIFYICONDATAW` bound to `hwnd`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &raw const nid);
        }

        Ok(Self {
            hwnd,
            current_icon: initial_icon,
            visual_state: TrayVisualState::Snow,
            current_tooltip: initial_tooltip,
            icons_dir,
        })
    }

    #[allow(unsafe_code)]
    pub fn re_add_if_explorer_restarted(&self) {
        if TASKBAR_RECREATED.with(|f| f.replace(false)) {
            let nid = build_nid(self.hwnd, self.current_icon, &self.current_tooltip);
            // SAFETY: `nid` references valid `self.hwnd` and optional `self.current_icon`.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_ADD, &raw const nid);
            }
        }
    }

    #[allow(unsafe_code)]
    pub fn update_visual(&mut self, state: TrayVisualState, tooltip: &str) {
        if state == self.visual_state && tooltip == self.current_tooltip {
            return;
        }
        let next_icon = if state == self.visual_state {
            None
        } else {
            load_tray_icon(&self.icons_dir, state)
        };
        let nid = build_nid(self.hwnd, next_icon.or(self.current_icon), tooltip);
        // SAFETY: `nid` is initialized with `cbSize` and valid `self.hwnd` / icon handle.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &raw const nid);
        }
        if let Some(new_icon) = next_icon
            && let Some(old) = self.current_icon.replace(new_icon)
        {
            // SAFETY: `old` was loaded by `LoadImageW(LR_LOADFROMFILE)` and is no longer referenced by `nid`.
            unsafe {
                let _ = DestroyIcon(old);
            }
        }
        self.visual_state = state;
        self.current_tooltip.clear();
        self.current_tooltip.push_str(tooltip);
    }

    #[allow(unsafe_code)]
    pub fn show_context_menu(&self, model: &TrayMenuModel<'_>) -> Option<TrayAction> {
        // SAFETY: `CreatePopupMenu` allocates fresh Win32 menu handles owned until `DestroyMenu`.
        let menu = unsafe { CreatePopupMenu().ok()? };
        // SAFETY: Second `CreatePopupMenu` allocates the presets submenu; on failure `menu` is destroyed cleanly.
        let sub_res = unsafe { CreatePopupMenu() };
        let Ok(sub) = sub_res else {
            // SAFETY: `menu` is unattached and destroyed before returning.
            unsafe {
                let _ = DestroyMenu(menu);
            }
            return None;
        };

        populate_tray_menus(menu, sub, model);

        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack `POINT` out-parameter; `self.hwnd` is our live tray window.
        let chosen = unsafe {
            let _ = GetCursorPos(&raw mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN).0,
                pt.x,
                pt.y,
                self.hwnd,
                None,
            )
            .0 as u32;
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            cmd
        };

        if chosen == 0 || chosen == u32::MAX {
            return None;
        }
        match chosen {
            CMD_SETTINGS => Some(TrayAction::OpenSettings),
            CMD_TOGGLE_PAUSE => Some(TrayAction::TogglePause),
            CMD_EXIT => Some(TrayAction::Exit),
            cmd if cmd >= CMD_PRESET_BASE => {
                let idx = (cmd - CMD_PRESET_BASE) as usize;
                model
                    .presets
                    .get(idx)
                    .map(|p| TrayAction::SwitchPreset(p.id.clone()))
            }
            _ => None,
        }
    }
}

#[allow(unsafe_code)]
fn populate_tray_menus(menu: HMENU, sub: HMENU, model: &TrayMenuModel<'_>) {
    let tr = model.locales.tray_strings(model.lang);
    for (idx, preset) in model.presets.iter().enumerate() {
        let flags = if preset.id == model.active_preset_id {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let display_name = if preset.built_in {
            model
                .locales
                .localized_builtin_preset_name(&preset.id, &preset.spec.name, model.lang)
        } else if preset.spec.name == "My scene" {
            tr.working_scene.to_string()
        } else {
            preset.spec.name.clone()
        };
        let label = to_wide_null(&display_name);
        // SAFETY: `sub` is a valid popup menu and `label` is a null-terminated UTF-16 string copied by `AppendMenuW`.
        let _ = unsafe {
            AppendMenuW(
                sub,
                flags,
                (CMD_PRESET_BASE + idx as u32) as usize,
                PCWSTR(label.as_ptr()),
            )
        };
    }

    let lbl_settings = to_wide_null(tr.settings);
    let lbl_pause = to_wide_null(if model.paused { tr.resume } else { tr.pause });
    let lbl_presets = to_wide_null(tr.presets);
    let lbl_exit = to_wide_null(tr.exit);

    // SAFETY: `menu` and `sub` are valid `HMENU` handles; all `lbl_*` buffers are null-terminated UTF-16 alive across `AppendMenuW`, and `MF_POPUP` transfers `sub` ownership to `menu`.
    unsafe {
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_SETTINGS as usize,
            PCWSTR(lbl_settings.as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_TOGGLE_PAUSE as usize,
            PCWSTR(lbl_pause.as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(lbl_presets.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_EXIT as usize,
            PCWSTR(lbl_exit.as_ptr()),
        );
    }
}

#[allow(unsafe_code)]
impl Drop for TrayController {
    fn drop(&mut self) {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_UID,
            ..Default::default()
        };
        // SAFETY: Removes tray notification icon before destroying its icon and host window.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &raw const nid);
        }
        if let Some(icon) = self.current_icon.take() {
            // SAFETY: `icon` was created via `LoadImageW` and is destroyed once on teardown.
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
        // SAFETY: `self.hwnd` is owned exclusively by `TrayController` and destroyed once on drop.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

thread_local! {
    static PENDING_TRAY_EVENT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static TASKBAR_CREATED_MSG: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static TASKBAR_RECREATED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn build_nid(hwnd: HWND, icon: Option<HICON>, tooltip: &str) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_MESSAGE
            | NIF_TIP
            | if icon.is_some() {
                NIF_ICON
            } else {
                windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS::default()
            },
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: icon.unwrap_or_default(),
        ..Default::default()
    };
    let wide: Vec<u16> = tooltip.encode_utf16().take(127).collect();
    for (i, ch) in wide.into_iter().enumerate() {
        nid.szTip[i] = ch;
    }
    nid
}

fn resolve_icons_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let next_to_exe = dir.join("assets").join("icons");
        if next_to_exe.exists() {
            return next_to_exe;
        }
        let dev_path = dir.join("..").join("..").join("assets").join("icons");
        if dev_path.exists() {
            return dev_path;
        }
    }
    PathBuf::from("assets/icons")
}

#[allow(unsafe_code)]
fn load_tray_icon(icons_dir: &Path, state: TrayVisualState) -> Option<HICON> {
    let filename = match state {
        TrayVisualState::Snow => "tray_snow.ico",
        TrayVisualState::NewYear => "tray_newyear.ico",
        TrayVisualState::Paused => "tray_paused.ico",
    };
    let full = icons_dir.join(filename);
    if !full.exists() {
        return None;
    }
    let wide = to_wide_null(&full.to_string_lossy());
    // SAFETY: `wide` is a null-terminated UTF-16 path alive across `LoadImageW`.
    let handle = unsafe {
        LoadImageW(
            None,
            PCWSTR(wide.as_ptr()),
            IMAGE_ICON,
            16,
            16,
            LR_LOADFROMFILE | LR_DEFAULTSIZE,
        )
        .ok()?
    };
    Some(HICON(handle.0))
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
