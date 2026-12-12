//! Whether a screen is being captured right now, for "Hide while screen sharing". Windows records
//! every capture session of an app under `CapabilityAccessManager\ConsentStore\graphicsCapture*`
//! (the source of its own "screen capture" indicator): a start time without a later stop time is
//! a capture in progress. Public API is none, so this reads the registry (no hook, no polling of
//! its own: the widget's feed asks when it refreshes).

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, FILETIME},
        System::{
            Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_QWORD, RegCloseKey, RegEnumKeyExW, RegGetValueW,
                RegOpenKeyExW,
            },
            SystemInformation::GetSystemTimeAsFileTime,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

const STORES: [&str; 2] = [
    r"Software\Microsoft\Windows\CapabilityAccessManager\ConsentStore\graphicsCaptureProgrammatic",
    r"Software\Microsoft\Windows\CapabilityAccessManager\ConsentStore\graphicsCaptureWithoutBorder",
];
/// A capture that "started" longer ago than this and never stopped is a stale entry (an app that
/// was killed), not a live share. In 100 ns ticks.
const STALE: u64 = 12 * 3600 * 10_000_000;

/// True while some app captures the screen.
pub fn screen_sharing() -> bool {
    let now = {
        let t: FILETIME = unsafe { GetSystemTimeAsFileTime() };
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    };
    STORES.iter().any(|store| walk(store, 2, now))
}

fn walk(path: &str, depth: u32, now: u64) -> bool {
    if capturing(path, now) {
        return true;
    }
    depth > 0 && subkeys(path).iter().any(|name| walk(&format!("{path}\\{name}"), depth - 1, now))
}

fn capturing(path: &str, now: u64) -> bool {
    let start = qword(path, w!("LastUsedTimeStart")).unwrap_or(0);
    let stop = qword(path, w!("LastUsedTimeStop")).unwrap_or(0);
    start != 0 && start > stop && now.saturating_sub(start) < STALE
}

fn qword(path: &str, name: PCWSTR) -> Option<u64> {
    let mut value = 0u64;
    let mut size = size_of::<u64>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            name,
            RRF_RT_REG_QWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (result == ERROR_SUCCESS).then_some(value)
}

fn subkeys(path: &str) -> Vec<String> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut buffer = [0u16; 512];
    for index in 0.. {
        let mut length = buffer.len() as u32;
        let result = unsafe {
            RegEnumKeyExW(key, index, Some(PWSTR(buffer.as_mut_ptr())), &mut length, None, None, None, None)
        };
        if result != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&buffer[..length as usize]));
    }
    let _ = unsafe { RegCloseKey(key) };
    names
}
