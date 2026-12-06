#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod state;
mod surfaces;
mod tray;
mod webview;

use tauri::{Manager, WindowEvent};

use state::AppState;

fn main() {
    tauri::Builder::default()
        // Must be the first plugin: a second launch only shows the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| surfaces::show_all(app)))
        .invoke_handler(tauri::generate_handler![commands::bootstrap, commands::ready, commands::set_language])
        .on_window_event(|window, event| {
            // Closing the hub only hides Zuno; Quit lives in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == surfaces::MAIN
            {
                api.prevent_close();
                surfaces::hide_all(window.app_handle());
            }
        })
        .setup(|app| {
            // State is managed before any window exists: pages call `bootstrap` as soon as they load.
            app.manage(AppState::load());
            let handle = app.handle();
            let state = handle.state::<AppState>();
            surfaces::create_main(handle, &state.text("main.title"), state.theme.material.window)?;
            surfaces::create_dock(handle, &state.text("dock.label"))?;
            app.manage(tray::create(handle, &state)?);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run Zuno");
}
