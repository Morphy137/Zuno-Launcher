//! Side by side with the Tauri app until the GPUI hub exists (phase 5): the dock's Open Zuno and
//! `+` open the installed Zuno's hub by launching it again, which its single instance turns into
//! "show the main window".

use std::path::PathBuf;

/// `%LOCALAPPDATA%\Zuno\zuno.exe`, where the per-user installer puts the Tauri app.
fn installed_zuno() -> Option<PathBuf> {
    let exe = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Zuno").join("zuno.exe");
    exe.is_file().then_some(exe)
}

pub fn open_hub() {
    let Some(exe) = installed_zuno() else {
        eprintln!("no installed Zuno to open the hub with");
        return;
    };
    // Off the UI thread: process creation can stall on antivirus scans.
    std::thread::spawn(move || {
        if let Err(e) = std::process::Command::new(&exe).spawn() {
            eprintln!("open hub via {} failed: {e}", exe.display());
        }
    });
}
