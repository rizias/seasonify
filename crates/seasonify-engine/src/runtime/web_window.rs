use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use crate::win32::tray::signal_existing_settings_close;

#[cfg(windows)]
fn find_app_browser_exe() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(root) = std::env::var_os(env_key) {
            candidates.push(
                PathBuf::from(&root)
                    .join("Microsoft")
                    .join("Edge")
                    .join("Application")
                    .join("msedge.exe"),
            );
            candidates.push(
                PathBuf::from(&root)
                    .join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe"),
            );
        }
    }
    if let Some(local) = std::env::var_os("LocalAppData") {
        candidates.push(
            PathBuf::from(local)
                .join("Google")
                .join("Chrome")
                .join("Application")
                .join("chrome.exe"),
        );
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(windows)]
#[derive(Default)]
pub(super) struct SettingsUiProcess {
    child: Option<Child>,
    job: Option<isize>,
}

#[cfg(windows)]
impl Drop for SettingsUiProcess {
    fn drop(&mut self) {
        self.close_job();
    }
}

#[cfg(windows)]
impl SettingsUiProcess {
    #[allow(unsafe_code)]
    fn attach_kill_on_close_job(&mut self, child: &Child) {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        use windows::core::PCWSTR;
        self.close_job();
        // SAFETY: Passing null security attributes and null name creates an anonymous Job Object.
        let Ok(job) = (unsafe { CreateJobObjectW(None, PCWSTR::null()) }) else {
            return;
        };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ptr = (&raw const info).cast::<core::ffi::c_void>();
        let len = core::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        // SAFETY: `job` is a valid owned Job Object handle and `info` is an initialized stack struct of `len` bytes.
        let ok =
            unsafe { SetInformationJobObject(job, JobObjectExtendedLimitInformation, ptr, len) };
        if ok.is_err() {
            // SAFETY: `job` was created by `CreateJobObjectW` and is not stored elsewhere.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(job);
            }
            return;
        }
        let proc_handle = HANDLE(child.as_raw_handle());
        // SAFETY: `job` is valid and `child` is a live owned `Child` handle.
        if unsafe { AssignProcessToJobObject(job, proc_handle) }.is_ok() {
            self.job = Some(job.0 as isize);
        } else {
            // SAFETY: `job` was created by `CreateJobObjectW` and assignment failed, so release it.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(job);
            }
        }
    }

    #[allow(unsafe_code)]
    fn terminate_job(&mut self) {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::TerminateJobObject;
        if let Some(raw) = self.job.take() {
            let job = HANDLE(raw as *mut core::ffi::c_void);
            // SAFETY: `job` is an owned Job Object handle created by `CreateJobObjectW`.
            unsafe {
                let _ = TerminateJobObject(job, 0);
                let _ = windows::Win32::Foundation::CloseHandle(job);
            }
        }
    }

    #[allow(unsafe_code)]
    fn close_job(&mut self) {
        use windows::Win32::Foundation::HANDLE;
        if let Some(raw) = self.job.take() {
            let job = HANDLE(raw as *mut core::ffi::c_void);
            // SAFETY: `job` is an owned Job Object handle closed exactly once.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(job);
            }
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn settings_window_matches(
    hwnd: windows::Win32::Foundation::HWND,
    target_pid: Option<u32>,
) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };
    let mut pid = 0u32;
    // SAFETY: `GetWindowThreadProcessId` writes the owning process id into the valid stack `pid`.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
    }
    if target_pid.is_some_and(|want| pid == want) {
        // SAFETY: `IsWindowVisible` is a read-only HWND query.
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return true;
        }
    }
    let mut title = [0u16; 128];
    // SAFETY: `title` is a writable UTF-16 buffer of exact capacity `title.len()`.
    let len = unsafe { GetWindowTextW(hwnd, &mut title) };
    if len <= 0 {
        return false;
    }
    let text = String::from_utf16_lossy(&title[..len as usize]);
    text.starts_with("Seasonify | ")
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn focus_settings_window(target_pid: u32) -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    use windows::core::BOOL;
    struct FocusCtx {
        pid: u32,
        focused: bool,
    }
    #[allow(unsafe_code)]
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to the live stack `FocusCtx` during synchronous `EnumWindows`.
        let ctx = unsafe { &mut *(lparam.0 as *mut FocusCtx) };
        if settings_window_matches(hwnd, Some(ctx.pid)) {
            // SAFETY: `hwnd` is a live top-level window matched during enumeration.
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            ctx.focused = true;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut ctx = FocusCtx {
        pid: target_pid,
        focused: false,
    };
    let ptr = (&raw mut ctx) as isize;
    // SAFETY: `EnumWindows` executes `cb` synchronously on this thread while `ctx` stays alive.
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(ptr));
    }
    ctx.focused
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn post_close_settings_windows(target_pid: Option<u32>) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, PostMessageW, WM_CLOSE};
    use windows::core::BOOL;
    #[allow(unsafe_code)]
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let pid_raw = lparam.0;
        let target = (pid_raw > 0).then_some(pid_raw as u32);
        if settings_window_matches(hwnd, target) {
            // SAFETY: `PostMessageW` posts an asynchronous `WM_CLOSE` to the matched top-level window.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        BOOL(1)
    }
    let lparam = LPARAM(target_pid.map_or(0, |p| p as isize));
    // SAFETY: `EnumWindows` runs `cb` synchronously with a pure integer `lparam`.
    unsafe {
        let _ = EnumWindows(Some(cb), lparam);
    }
}

#[cfg(windows)]
pub(super) fn is_dir_writable(dir: &std::path::Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-probe-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(windows)]
pub(super) fn resolve_webui_profile_dir(portable: Option<PathBuf>, fallback: PathBuf) -> PathBuf {
    portable
        .filter(|dir| is_dir_writable(dir))
        .unwrap_or_else(|| {
            let _ = std::fs::create_dir_all(&fallback);
            fallback
        })
}

#[cfg(windows)]
fn settings_webui_profile_dir() -> PathBuf {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("data").join("webui-profile")));
    let fallback = std::env::temp_dir().join("Seasonify").join("webui-profile");
    let dir = resolve_webui_profile_dir(portable, fallback);
    let prefs = dir.join("Default").join("Preferences");
    if let Err(err) = std::fs::remove_file(&prefs)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        let _ = err;
    }
    dir
}

#[cfg(windows)]
pub(super) fn spawn_settings_ui(url: &str, ui: &mut SettingsUiProcess) {
    if let Some(child) = ui.child.as_mut() {
        if let Ok(None) = child.try_wait() {
            let _ = focus_settings_window(child.id());
            return;
        }
        ui.child = None;
        ui.close_job();
    }
    let profile_dir = settings_webui_profile_dir();
    let app_arg = format!("--app={url}");
    let profile_arg = format!("--user-data-dir={}", profile_dir.display());
    let browser = find_app_browser_exe().unwrap_or_else(|| PathBuf::from("msedge.exe"));
    if let Ok(child) = Command::new(browser)
        .arg(&app_arg)
        .arg(&profile_arg)
        .arg("--window-size=960,656")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-features=msEdgeSidebarV2,EdgeSidebar")
        .spawn()
    {
        ui.attach_kill_on_close_job(&child);
        ui.child = Some(child);
        return;
    }
    let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
}

#[cfg(windows)]
pub(super) fn close_settings_ui(ui: &mut SettingsUiProcess) {
    let _ = signal_existing_settings_close();
    let pid = ui.child.as_ref().map(Child::id);
    post_close_settings_windows(pid);
    if let Some(mut child) = ui.child.take() {
        let deadline = Instant::now() + Duration::from_millis(250);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => {
                    ui.terminate_job();
                    return;
                }
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                _ => break,
            }
        }
        ui.terminate_job();
        let _ = child.kill();
        let _ = child.wait();
    } else {
        ui.terminate_job();
    }
}
