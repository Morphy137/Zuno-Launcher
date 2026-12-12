//! Launching single items. Apps go through their `shell:AppsFolder` path (the same handle the
//! Start menu uses, valid for Win32 and Store alike); folders open in Explorer; scripts run in
//! a visible PowerShell console.

use std::{os::windows::process::CommandExt, path::Path, process::Command};

use windows::{
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    catalog::model::SHELL_PREFIX,
    config::{Item, Target},
    window::identity::has_exe_extension,
};

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

pub fn launch(item: &Item) -> Result<(), String> {
    match &item.target {
        Target::StoreApp { aumid } => shell_open(&format!("{SHELL_PREFIX}{aumid}"), None, None),
        Target::Win32App { path, args } => launch_classic(path, args.as_deref()),
        Target::Folder { path } => {
            if Path::new(path).is_dir() {
                shell_open(path, None, None)
            } else {
                Err(format!("folder not found: {path}"))
            }
        }
        Target::Script { path } => launch_script(path),
    }
}

/// Opens an `https://` page in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(format!("not a web address: {url}"));
    }
    shell_open(url, None, None)
}

/// Opens (or brings forward) the Discord app through the protocol it registers.
pub fn open_discord() -> Result<(), String> {
    shell_open("discord://", None, None)
}

/// Opens Windows' notification access page.
pub fn open_notification_access() -> Result<(), String> {
    shell_open("ms-settings:privacy-notifications", None, None)
}

/// `path` is an AppsFolder parsing name; an executable path that is not in the shell list is
/// opened directly. Arguments need the executable itself (AppsFolder items ignore them), as in
/// the set launcher.
fn launch_classic(path: &str, args: Option<&str>) -> Result<(), String> {
    let args = args.map(str::trim).filter(|a| !a.is_empty());
    if args.is_some() && has_exe_extension(path) && Path::new(path).is_file() {
        let dir = Path::new(path).parent().map(|p| p.to_string_lossy().into_owned());
        return shell_open(path, args, dir.as_deref());
    }
    shell_open(&format!("{SHELL_PREFIX}{path}"), None, None)
        .or_else(|shell_error| if Path::new(path).is_file() { shell_open(path, args, None) } else { Err(shell_error) })
}

fn launch_script(path: &str) -> Result<(), String> {
    let script = Path::new(path);
    if !script.is_file() {
        return Err(format!("script not found: {path}"));
    }
    // RemoteSigned for this process only: runs local scripts under the default Windows policy
    // without weakening the user's machine-wide setting.
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-ExecutionPolicy", "RemoteSigned", "-File", path]).creation_flags(CREATE_NEW_CONSOLE);
    if let Some(dir) = script.parent() {
        command.current_dir(dir);
    }
    command.spawn().map(drop).map_err(|e| e.to_string())
}

/// `ShellExecuteW("open")` on its own STA thread, so a slow shell extension or UAC prompt never
/// blocks the caller.
fn shell_open(target: &str, params: Option<&str>, dir: Option<&str>) -> Result<(), String> {
    let target = HSTRING::from(target);
    let params = params.map(HSTRING::from);
    let dir = dir.map(HSTRING::from);
    let pcwstr = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                // SAFETY: balanced with CoUninitialize below, on the same thread.
                let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                let result = unsafe {
                    ShellExecuteW(
                        None,
                        w!("open"),
                        PCWSTR(target.as_ptr()),
                        pcwstr(&params),
                        pcwstr(&dir),
                        SW_SHOWNORMAL,
                    )
                };
                if initialized {
                    unsafe { CoUninitialize() };
                }
                // Values above 32 mean success (legacy HINSTANCE convention).
                if result.0 as usize > 32 {
                    Ok(())
                } else {
                    Err(format!("ShellExecute failed ({})", result.0 as usize))
                }
            })
            .join()
            .unwrap_or_else(|_| Err("launch thread panicked".into()))
    })
}
