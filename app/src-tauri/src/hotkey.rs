//! The configurable global hotkey that toggles the main window.

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{state::AppState, surfaces};

/// Registers `accelerator` (e.g. `ctrl+alt+z`), replacing any previous Zuno hotkey.
pub fn register<R: Runtime>(app: &AppHandle<R>, accelerator: &str) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    shortcuts
        .on_shortcut(accelerator, |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                surfaces::toggle_main(app);
            }
        })
        .map_err(|e| e.to_string())
}

/// Registers the saved hotkey at start. A hotkey another app already owns is logged, not fatal.
pub fn register_saved<R: Runtime>(app: &AppHandle<R>) {
    let accelerator = app.state::<AppState>().lock().config.general.hotkey.clone();
    if let Err(e) = register(app, &accelerator) {
        eprintln!("global hotkey {accelerator} not registered: {e}");
    }
}
