//! Starting a set item so its window can be found afterwards (S1): `ShellExecuteExW` with
//! `SEE_MASK_NOCLOSEPROCESS` for apps, folders and scripts, `IApplicationActivationManager` for
//! Store apps. The process handle is read right away: the image and AUMID of a launcher stub
//! (an app execution alias such as `wt.exe`) identify the real window after the stub exits.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::{
            Com::{CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            Threading::{GetProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Shell::{
                AO_NONE, ApplicationActivationManager, IApplicationActivationManager, SEE_MASK_FLAG_NO_UI,
                SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    catalog::model::SHELL_PREFIX,
    config::{Item, Target},
    window::{
        desktop::{aumid_of, image_of},
        identity::has_exe_extension,
    },
};

/// What is known about the process a launch started. Every field is optional: shell
/// activations may hand off without a process, and stubs exit right away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launched {
    pub pid: Option<u32>,
    pub image: Option<String>,
    pub aumid: Option<String>,
}

/// Launches `item`. Blocks on the shell (slow extensions, UAC): call it from its own thread.
pub fn start(item: &Item) -> Result<Launched, String> {
    // SAFETY: balanced with CoUninitialize below, on the same thread.
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let result = match &item.target {
        Target::StoreApp { aumid } => activate(aumid),
        Target::Win32App { path, args } => {
            if is_exe_file(path) {
                let dir = Path::new(path).parent().map(|p| p.to_string_lossy().into_owned());
                shell_execute(path, args.as_deref(), dir.as_deref())
            } else {
                shell_execute(&format!("{SHELL_PREFIX}{path}"), None, None)
            }
        }
        Target::Folder { path } => {
            if Path::new(path).is_dir() {
                shell_execute("explorer.exe", Some(&explorer_arg(path)), None)
            } else {
                Err(format!("folder not found: {path}"))
            }
        }
        Target::Script { path } => {
            let script = Path::new(path);
            if script.is_file() {
                // RemoteSigned for this process only (see decisions: scripts).
                let params = format!("-NoProfile -ExecutionPolicy RemoteSigned -File \"{path}\"");
                let dir = script.parent().map(|p| p.to_string_lossy().into_owned());
                shell_execute("powershell.exe", Some(&params), dir.as_deref())
            } else {
                Err(format!("script not found: {path}"))
            }
        }
    };
    if initialized {
        unsafe { CoUninitialize() };
    }
    result
}

fn is_exe_file(path: &str) -> bool {
    has_exe_extension(path) && Path::new(path).is_file()
}

/// Explorer opens *Documents* for forward-slash paths, and `"D:\"` would escape the quote.
fn explorer_arg(path: &str) -> String {
    let path = path.replace('/', "\\");
    let trimmed = path.trim_end_matches('\\');
    if trimmed.len() <= 2 { format!("{trimmed}\\") } else { format!("\"{trimmed}\"") }
}

fn activate(aumid: &str) -> Result<Launched, String> {
    unsafe {
        let manager: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER).map_err(|e| e.to_string())?;
        let pid =
            manager.ActivateApplication(&HSTRING::from(aumid), &HSTRING::new(), AO_NONE).map_err(|e| e.to_string())?;
        let image = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().and_then(|process| {
            let image = image_of(process);
            let _ = CloseHandle(process);
            image
        });
        Ok(Launched { pid: (pid != 0).then_some(pid), image, aumid: Some(aumid.to_string()) })
    }
}

fn shell_execute(file: &str, params: Option<&str>, dir: Option<&str>) -> Result<Launched, String> {
    let file = HSTRING::from(file);
    let params = params.map(HSTRING::from);
    let dir = dir.map(HSTRING::from);
    let pcwstr = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Without SEE_MASK_NO_CONSOLE a console program (a script) gets a console of its own.
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: pcwstr(&params),
        lpDirectory: pcwstr(&dir),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| e.to_string())?;
        if info.hProcess.is_invalid() {
            return Ok(Launched::default());
        }
        let pid = GetProcessId(info.hProcess);
        let launched =
            Launched { pid: (pid != 0).then_some(pid), image: image_of(info.hProcess), aumid: aumid_of(info.hProcess) };
        let _ = CloseHandle(info.hProcess);
        Ok(launched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_arguments_use_backslashes_and_never_escape_the_quote() {
        assert_eq!(explorer_arg("C:/Work/Docs/"), r#""C:\Work\Docs""#);
        assert_eq!(explorer_arg(r"D:\"), r"D:\");
        assert_eq!(explorer_arg(r"C:\My Files"), r#""C:\My Files""#);
    }

    #[test]
    fn non_ascii_paths_do_not_panic() {
        assert!(!is_exe_file(r"C:\Apps\Pokémon"));
        assert!(!is_exe_file("C:\\Apps\\日本語"));
    }
}
