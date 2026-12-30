pub mod autostart;
pub mod d2d;
pub mod overlay;
pub mod pipe;
pub mod sandbox;
pub mod tracker;
pub mod tray;

#[allow(unsafe_code)]
pub fn attach_parent_console_if_available() {
    // SAFETY: `GetStdHandle`, `GetFileType`, and `AttachConsole` are thread-safe Win32 console queries
    unsafe {
        use windows::Win32::Storage::FileSystem::{FILE_TYPE_UNKNOWN, GetFileType};
        use windows::Win32::System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
        };
        let needs_console = match GetStdHandle(STD_OUTPUT_HANDLE) {
            Ok(h) if !h.is_invalid() => GetFileType(h) == FILE_TYPE_UNKNOWN,
            _ => true,
        };
        if needs_console {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
