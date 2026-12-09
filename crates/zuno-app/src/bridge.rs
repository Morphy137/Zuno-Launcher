//! Side by side with the Tauri app until phase 7 brings Settings to the GPUI hub: the hub's gear
//! opens the installed Zuno's Settings view by launching it with `--settings`, which its single
//! instance turns into "show the main window on Settings".

use std::path::PathBuf;

/// `%LOCALAPPDATA%\Zuno\zuno.exe`, where the per-user installer puts the Tauri app.
fn installed_zuno() -> Option<PathBuf> {
    let exe = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Zuno").join("zuno.exe");
    exe.is_file().then_some(exe)
}

pub fn open_settings() {
    let Some(exe) = installed_zuno() else {
        eprintln!("no installed Zuno to open Settings with");
        return;
    };
    // Off the UI thread: process creation can stall on antivirus scans.
    std::thread::spawn(move || {
        if let Err(e) = std::process::Command::new(&exe).arg("--settings").spawn() {
            eprintln!("open settings via {} failed: {e}", exe.display());
        }
    });
}
