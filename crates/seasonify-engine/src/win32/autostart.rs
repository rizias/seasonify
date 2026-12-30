use std::path::Path;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("Seasonify");

#[allow(unsafe_code)]
pub fn is_registered() -> bool {
    let mut hkey = HKEY::default();
    // SAFETY: `RUN_SUBKEY` is a static null-terminated UTF-16 string and `hkey` is a valid stack out-pointer.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            Some(0),
            KEY_QUERY_VALUE,
            &raw mut hkey,
        )
    };
    if status.is_err() {
        return false;
    }
    let mut size = 0u32;
    // SAFETY: `hkey` was just opened by `RegOpenKeyExW`, `VALUE_NAME` is null-terminated UTF-16, and `size` is valid.
    let exists = unsafe {
        RegQueryValueExW(hkey, VALUE_NAME, None, None, None, Some(&raw mut size)).is_ok()
    };
    // SAFETY: `hkey` is owned by this stack frame and used nowhere after closing.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    exists
}

#[allow(unsafe_code)]
pub fn set_registered(enable: bool, exe_path: &Path) -> Result<bool, String> {
    let mut hkey = HKEY::default();
    // SAFETY: `RUN_SUBKEY` is a static null-terminated UTF-16 constant and `hkey` is a valid out-pointer.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            Some(0),
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &raw mut hkey,
            None,
        )
    };
    if status.is_err() {
        return Err(format!("RegCreateKeyExW failed: {status:?}"));
    }

    let result = if enable {
        let quoted = format!("\"{}\"", exe_path.display());
        let wide: Vec<u16> = quoted.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is a contiguous initialized `u16` slice alive across `RegSetValueExW`; `u8` has alignment 1 and `wide.len() * 2` is its exact byte length.
        let bytes =
            unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
        // SAFETY: `hkey` is open with `KEY_SET_VALUE`, `VALUE_NAME` is null-terminated UTF-16, and `bytes` is a null-terminated UTF-16 `REG_SZ` buffer.
        let st = unsafe { RegSetValueExW(hkey, VALUE_NAME, Some(0), REG_SZ, Some(bytes)) };
        if st.is_err() {
            Err(format!("RegSetValueExW failed: {st:?}"))
        } else {
            Ok(true)
        }
    } else {
        // SAFETY: `hkey` is open with `KEY_SET_VALUE` and `VALUE_NAME` is a static null-terminated UTF-16 string.
        let _ = unsafe { RegDeleteValueW(hkey, VALUE_NAME) };
        Ok(false)
    };

    // SAFETY: `hkey` was opened in this call and is closed once before returning.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}
