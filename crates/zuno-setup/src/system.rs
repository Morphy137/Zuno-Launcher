//! Small Win32 helpers.

use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HWND},
        Globalization::GetUserDefaultUILanguage,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
            Environment::GetCommandLineW,
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
            Threading::CreateMutexW,
        },
        UI::{
            Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, FindWindowW, IsIconic, MB_ICONERROR, MB_OK, MessageBoxW, SW_RESTORE,
                SetForegroundWindow, ShowWindow,
            },
        },
    },
    core::{HSTRING, w},
};

use crate::{setup::PRODUCT, window::CLASS};

/// The command line after the program's own path, untouched.
pub fn raw_arguments() -> String {
    // SAFETY: the system keeps the command line alive for the whole process.
    let line = unsafe { GetCommandLineW().to_string() }.unwrap_or_default();
    after_program(&line).to_owned()
}

fn after_program(line: &str) -> &str {
    let rest = match line.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').map_or("", |(_, rest)| rest),
        None => line.split_once(char::is_whitespace).map_or("", |(_, rest)| rest),
    };
    rest.trim()
}

/// A command whose arguments are passed exactly as written.
pub fn raw_command(program: &Path, arguments: &str) -> Command {
    let mut command = Command::new(program);
    command.raw_arg(arguments);
    command
}

/// `value` of `key` under HKCU; an empty name reads the default value.
pub fn registry_string(key: &str, value: &str) -> Option<String> {
    let (key, value) = (HSTRING::from(key), HSTRING::from(value));
    let mut buffer = [0u16; 1024];
    let mut size = u32::try_from(size_of_val(&buffer)).expect("a small buffer");
    // SAFETY: `size` is the size of `buffer` in bytes; both outlive the call.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let length = buffer.iter().position(|&c| c == 0)?;
    (result == ERROR_SUCCESS && length > 0).then(|| String::from_utf16_lossy(&buffer[..length]))
}

pub fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from)
}

pub fn windows_is_in_spanish() -> bool {
    const LANG_SPANISH: u16 = 0x0A;
    // The low ten bits are the language, the rest its region.
    unsafe { GetUserDefaultUILanguage() & 0x3FF == LANG_SPANISH }
}

/// False when the window is already open, which comes to the front instead.
pub fn claim_single_window() -> bool {
    let name = HSTRING::from(format!(r"Local\{PRODUCT}Setup"));
    // SAFETY: the handle is kept until the process ends on purpose.
    unsafe {
        let _ = CreateMutexW(None, true, &name);
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(window) = FindWindowW(CLASS, None) {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
        false
    }
}

/// Lets a process we just started put its window in front.
pub fn let_take_foreground(process: u32) {
    let _ = unsafe { AllowSetForegroundWindow(process) };
}

/// The system's folder picker; `None` when the user closes it.
pub fn pick_folder(owner: HWND) -> Option<PathBuf> {
    // SAFETY: COM is initialised on this thread by `window::open`; the string is freed once copied.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let folder = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast()));
        folder
    }
}

pub fn message(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Zuno"), MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_keep_their_quotes_and_spaces() {
        assert_eq!(after_program(r#""C:\My files\setup.exe" /S /D=C:\My apps"#), r"/S /D=C:\My apps");
        assert_eq!(after_program(r"setup.exe /P /R"), "/P /R");
        assert_eq!(after_program(r#""C:\setup.exe""#), "");
        assert_eq!(after_program("setup.exe"), "");
    }

    #[test]
    fn a_missing_registry_value_is_none() {
        assert_eq!(registry_string(r"Software\Zuno-test-key-that-does-not-exist", ""), None);
    }
}
