//! Side by side with the Tauri app until phase 8 removes it: both share one "start with Windows"
//! entry, which must keep pointing at the installed Zuno, not at a preview build.

use std::path::PathBuf;

use zuno_core::autostart;

/// `%LOCALAPPDATA%\Zuno\zuno.exe`, where the per-user installer puts the Tauri app.
fn installed_zuno() -> Option<PathBuf> {
    let exe = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Zuno").join("zuno.exe");
    exe.is_file().then_some(exe)
}

/// Registers (the installed Zuno, or else this executable) or removes the sign-in entry.
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    if !enabled {
        return autostart::set(None);
    }
    let exe = match installed_zuno() {
        Some(exe) => exe,
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    autostart::set(Some(&exe.to_string_lossy()))
}
