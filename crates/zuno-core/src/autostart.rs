//! "Start with Windows": the per-user `Run` key. The registry is the source of truth, so the
//! toggle in Settings also reflects changes made elsewhere (Task Manager's Startup apps page
//! disables an entry through `StartupApproved` without removing it).

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SAM_FLAGS, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
            RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
        },
    },
    core::{PCWSTR, w},
};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE: PCWSTR = w!("Zuno");

/// The command line stored in the Run key for `exe`.
pub fn command_for(exe: &str) -> String {
    format!("\"{exe}\"")
}

/// True when Zuno is registered to start at sign-in and not disabled in Task Manager.
pub fn is_enabled() -> bool {
    let registered = read_string(RUN_KEY, VALUE).is_some_and(|v| !v.trim().is_empty());
    registered && !disabled_in_task_manager()
}

/// Registers the running executable (`true`) or removes (`false`) the sign-in entry.
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if !enabled {
        return set(None);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    set(Some(&exe.to_string_lossy()))
}

/// Registers (`Some(exe)`) or removes (`None`) the sign-in entry.
pub fn set(exe: Option<&str>) -> Result<(), String> {
    match exe {
        Some(exe) => {
            let key = open(RUN_KEY, KEY_SET_VALUE)?;
            let data: Vec<u16> = command_for(exe).encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `data` is a NUL-terminated UTF-16 buffer that outlives the call.
            let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), data.len() * 2) };
            let result = unsafe { RegSetValueExW(key, VALUE, None, REG_SZ, Some(bytes)) };
            close(key);
            check(result)?;
            // An entry turned off in Task Manager stays off until its approval value is gone.
            if let Ok(key) = open(APPROVED_KEY, KEY_SET_VALUE) {
                let _ = unsafe { RegDeleteValueW(key, VALUE) };
                close(key);
            }
            Ok(())
        }
        None => {
            let key = open(RUN_KEY, KEY_SET_VALUE)?;
            let result = unsafe { RegDeleteValueW(key, VALUE) };
            close(key);
            if result == ERROR_FILE_NOT_FOUND { Ok(()) } else { check(result) }
        }
    }
}

/// Task Manager writes 12 bytes; an odd first byte (3) means "disabled".
fn disabled_in_task_manager() -> bool {
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED_KEY,
            VALUE,
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    result == ERROR_SUCCESS && size > 0 && data[0] & 1 == 1
}

pub(crate) fn read_string(key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut size = 0u32;
    let probe = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_SZ, None, None, Some(&mut size)) };
    if probe != ERROR_SUCCESS || size == 0 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn open(path: PCWSTR, access: REG_SAM_FLAGS) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    check(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, access | KEY_READ, &mut key) })?;
    Ok(key)
}

fn close(key: HKEY) {
    let _ = unsafe { RegCloseKey(key) };
}

fn check(result: WIN32_ERROR) -> Result<(), String> {
    if result == ERROR_SUCCESS { Ok(()) } else { Err(windows::core::Error::from(result.to_hresult()).message()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_paths_with_spaces() {
        assert_eq!(command_for(r"C:\Program Files\Zuno\zuno.exe"), r#""C:\Program Files\Zuno\zuno.exe""#);
    }

    #[test]
    fn reading_a_missing_value_is_none() {
        assert_eq!(read_string(RUN_KEY, w!("Zuno-test-value-that-does-not-exist")), None);
    }
}
