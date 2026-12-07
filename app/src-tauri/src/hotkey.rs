//! Configurable global hotkeys: one toggles the main window, the other the dock.

use std::sync::Mutex;

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{dock, state::AppState, surfaces};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Main,
    Dock,
}

/// Error codes the UI turns into messages: the other Zuno hotkey has it, or Windows refused it
/// (another app owns it, or the accelerator is invalid).
pub const CONFLICT: &str = "conflict";
pub const UNAVAILABLE: &str = "unavailable";

/// Accelerator currently registered for each action, so changing one never drops the other.
static REGISTERED: Mutex<[Option<String>; 2]> = Mutex::new([None, None]);

fn slot(action: Action) -> usize {
    action as usize
}

fn bind<R: Runtime>(app: &AppHandle<R>, action: Action, accelerator: &str) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    let mut registered = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    let other = &registered[1 - slot(action)];
    if other.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(accelerator)) {
        return Err(CONFLICT.into());
    }
    if let Some(previous) = registered[slot(action)].take() {
        let _ = shortcuts.unregister(previous.as_str());
    }
    shortcuts
        .on_shortcut(accelerator, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                match action {
                    Action::Main => surfaces::toggle_main(app),
                    Action::Dock => dock::toggle_from_hotkey(),
                }
            }
        })
        .map_err(|e| {
            eprintln!("global hotkey {accelerator} rejected: {e}");
            UNAVAILABLE.to_string()
        })?;
    registered[slot(action)] = Some(accelerator.to_string());
    Ok(())
}

/// Registers the main-window hotkey (e.g. `ctrl+alt+z`), replacing the previous one.
pub fn register<R: Runtime>(app: &AppHandle<R>, accelerator: &str) -> Result<(), String> {
    bind(app, Action::Main, accelerator)
}

/// Registers the dock hotkey (e.g. `ctrl+alt+d`), replacing the previous one.
pub fn register_dock<R: Runtime>(app: &AppHandle<R>, accelerator: &str) -> Result<(), String> {
    bind(app, Action::Dock, accelerator)
}

/// Registers the saved hotkeys (at start, and after an import or reset). A hotkey another app already owns is logged, not fatal.
pub fn register_saved<R: Runtime>(app: &AppHandle<R>) {
    let (main, dock) = {
        let state = app.state::<AppState>();
        let inner = state.lock();
        (inner.config.general.hotkey.clone(), inner.config.dock.hotkey.clone())
    };
    // Start clean: an imported config may swap the two accelerators.
    {
        let mut registered = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
        for previous in registered.iter_mut().filter_map(Option::take) {
            let _ = app.global_shortcut().unregister(previous.as_str());
        }
    }
    for (accelerator, result) in [(&main, register(app, &main)), (&dock, register_dock(app, &dock))] {
        if let Err(e) = result {
            eprintln!("global hotkey {accelerator} not registered: {e}");
        }
    }
}
