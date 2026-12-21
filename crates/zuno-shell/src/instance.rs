//! Single instance: a named mutex decides which launch is the primary one; a later launch hands
//! its arguments to the primary's service window (`WM_COPYDATA`) and exits.

use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, Threading::CreateMutexW},
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
            WM_COPYDATA,
        },
    },
    core::HSTRING,
};

/// `COPYDATASTRUCT::dwData` marking an activation request ("ZUNO").
pub(crate) const ACTIVATE_MAGIC: usize = 0x5A55_4E4F;

pub enum Instance {
    /// This process is the primary instance while the guard lives.
    Primary(InstanceGuard),
    /// Another process already holds the instance.
    Secondary,
}

/// Holds the instance mutex; pass it to [`crate::ShellService::start`] so later launches find
/// this process.
#[derive(Debug)]
pub struct InstanceGuard {
    mutex: HANDLE,
    pub(crate) name: String,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.mutex);
        }
    }
}

/// Window class of the primary's service window for instance `name`.
pub(crate) fn service_class(name: &str) -> String {
    format!("Zuno.Shell.{name}")
}

/// The instance name: `Zuno`, or `Isolated.<tag>` for a dev instance started with
/// `ZUNO_ISOLATED=<tag>` (stable, so a later `--quit` with the same tag reaches it).
pub fn instance_name(isolated: Option<&std::ffi::OsStr>) -> String {
    let tag: String = isolated
        .map(|tag| tag.to_string_lossy())
        .unwrap_or_default()
        .chars()
        // Object names cannot hold a backslash; keep the tag to a plain token.
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if tag.is_empty() { "Zuno".to_string() } else { format!("Isolated.{tag}") }
}

/// Claims instance `name` (per user session).
pub fn acquire(name: &str) -> windows::core::Result<Instance> {
    let mutex = match unsafe { CreateMutexW(None, false, &HSTRING::from(format!("Local\\Zuno.Instance.{name}"))) } {
        Ok(mutex) => mutex,
        // An elevated primary owns the mutex and its DACL keeps this process out.
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            eprintln!("instance {name} is held by an elevated process: handing over to it");
            return Ok(Instance::Secondary);
        }
        Err(e) => return Err(e),
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(mutex);
        }
        return Ok(Instance::Secondary);
    }
    Ok(Instance::Primary(InstanceGuard { mutex, name: name.to_string() }))
}

/// Asks the primary instance `name` to activate itself with `args`. Waits up to 3 s for its
/// service window (it may still be starting). Returns whether the primary received it.
pub fn activate_running(name: &str, args: &[String]) -> bool {
    let class = HSTRING::from(service_class(name));
    let deadline = Instant::now() + Duration::from_secs(3);
    let target = loop {
        if let Ok(hwnd) = unsafe { FindWindowW(&class, None) } {
            break hwnd;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let payload = encode_args(args);
    let data = COPYDATASTRUCT {
        dwData: ACTIVATE_MAGIC,
        cbData: (payload.len() * 2) as u32,
        lpData: payload.as_ptr() as *mut _,
    };
    unsafe {
        // The launched process owns the foreground right; hand it over so the primary can raise
        // its window.
        let mut pid = 0;
        GetWindowThreadProcessId(target, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let mut result = 0;
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            3000,
            Some(&mut result),
        )
        .0 != 0
            && result != 0
    }
}

/// Arguments as UTF-16, each terminated by NUL.
pub(crate) fn encode_args(args: &[String]) -> Vec<u16> {
    args.iter().flat_map(|a| a.encode_utf16().chain([0])).collect()
}

pub(crate) fn decode_args(data: &[u16]) -> Vec<String> {
    let data = data.strip_suffix(&[0]).unwrap_or(data);
    if data.is_empty() {
        return Vec::new();
    }
    data.split(|&c| c == 0).map(String::from_utf16_lossy).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_instances_have_stable_names() {
        use std::ffi::OsStr;
        assert_eq!(instance_name(None), "Zuno");
        assert_eq!(instance_name(Some(OsStr::new(""))), "Zuno");
        assert_eq!(instance_name(Some(OsStr::new("1"))), "Isolated.1");
        assert_eq!(instance_name(Some(OsStr::new("qa-2"))), "Isolated.qa-2");
        assert_eq!(instance_name(Some(OsStr::new(r"a\b"))), "Isolated.ab");
    }

    #[test]
    fn args_round_trip() {
        for args in [vec![], vec![String::new()], vec!["--hub".into(), "C:\\Zuno ñ".into(), String::new()]] {
            let args: Vec<String> = args;
            assert_eq!(decode_args(&encode_args(&args)), if args == [String::new()] { vec![] } else { args });
        }
    }
}
