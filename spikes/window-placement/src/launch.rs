//! Launching targets: exe, folder, PowerShell script, Store AUMID.

use std::path::Path;

use serde::Serialize;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::Win32::System::Threading::GetProcessId;
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, ShellExecuteExW, AO_NONE,
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::win;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Exe,
    Folder,
    Script,
    Aumid,
}

#[derive(Debug, Clone)]
pub struct Target {
    pub kind: Kind,
    pub value: String,
    pub args: Option<String>,
}

impl Target {
    pub fn parse(raw: &str, args: Option<String>) -> Self {
        let lower = raw.to_ascii_lowercase();
        let (kind, value) = if let Some(rest) = lower
            .strip_prefix("shell:appsfolder\\")
            .map(|_| &raw["shell:AppsFolder\\".len()..])
        {
            (Kind::Aumid, rest.to_string())
        } else if raw.contains('!') && !Path::new(raw).exists() {
            (Kind::Aumid, raw.to_string())
        } else if Path::new(raw).is_dir() {
            // explorer.exe silently opens Documents for paths with forward slashes.
            (Kind::Folder, raw.replace('/', "\\"))
        } else if lower.ends_with(".ps1") {
            (Kind::Script, raw.to_string())
        } else {
            (Kind::Exe, raw.to_string())
        };
        Self { kind, value, args }
    }

    /// Lowercase exe name we expect to own the window, when it is predictable.
    pub fn expected_exe(&self) -> Option<String> {
        match self.kind {
            Kind::Folder => Some("explorer.exe".into()),
            Kind::Exe => Path::new(&self.value)
                .file_name()
                .map(|f| f.to_string_lossy().to_ascii_lowercase()),
            Kind::Script | Kind::Aumid => None,
        }
    }
}

/// What we know about the process we started (it may exit right away, handing off).
#[derive(Debug, Default, Clone)]
pub struct Launched {
    pub pid: Option<u32>,
    pub exe: Option<String>,
    pub aumid: Option<String>,
}

pub fn launch(t: &Target) -> windows::core::Result<Launched> {
    match t.kind {
        Kind::Aumid => unsafe {
            let mgr: IApplicationActivationManager =
                CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
            let args = HSTRING::from(t.args.clone().unwrap_or_default());
            let pid = mgr.ActivateApplication(&HSTRING::from(&t.value), &args, AO_NONE)?;
            Ok(Launched { pid: Some(pid), exe: None, aumid: Some(t.value.clone()) })
        },
        // Explicit explorer.exe so we get a pid: it shows the PID strategy failing because the
        // short-lived explorer hands the folder over to the existing shell process.
        Kind::Folder => shell_execute("explorer.exe", Some(&format!("\"{}\"", t.value))),
        Kind::Script => shell_execute(
            "powershell.exe",
            Some(&format!(
                "-NoExit -NoProfile -ExecutionPolicy Bypass -File \"{}\" {}",
                t.value,
                t.args.clone().unwrap_or_default()
            )),
        ),
        Kind::Exe => shell_execute(&t.value, t.args.as_deref()),
    }
}

fn shell_execute(file: &str, params: Option<&str>) -> windows::core::Result<Launched> {
    let file_w = HSTRING::from(file);
    let params_w = params.map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        lpVerb: windows::core::w!("open"),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: params_w.as_ref().map(|p| PCWSTR(p.as_ptr())).unwrap_or(PCWSTR::null()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info)?;
        if info.hProcess.is_invalid() {
            return Ok(Launched::default());
        }
        let pid = GetProcessId(info.hProcess);
        let out = Launched {
            pid: (pid != 0).then_some(pid),
            exe: win::image_path_of(info.hProcess),
            aumid: win::aumid_of(info.hProcess),
        };
        let _ = CloseHandle(info.hProcess);
        Ok(out)
    }
}
