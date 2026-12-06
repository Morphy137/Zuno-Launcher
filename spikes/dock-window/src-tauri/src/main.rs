#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod dock;
mod fullscreen;
mod geometry;
mod hotzone;
mod log;
mod webview;

use tauri::{RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::ShortcutState;
use windows::Win32::Foundation::HWND;

const HOTKEY: &str = "ctrl+alt+z";

#[tauri::command]
fn pointer_enter() {
    dock::disarm_hide_timer();
}

#[tauri::command]
fn pointer_leave() {
    dock::arm_hide_timer();
}

#[tauri::command]
fn frame_presented(token: u32) {
    dock::on_frame_presented(token);
}

#[tauri::command]
fn ready() {
    dock::on_page_ready();
}

#[tauri::command]
fn backdrop() -> String {
    dock::backdrop_name()
}

fn main() {
    log::init();
    let cfg = config::Config::from_env();
    let shortcuts = tauri_plugin_global_shortcut::Builder::new()
        .with_shortcuts([HOTKEY])
        .expect("valid shortcut")
        .with_handler(|app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let _ = app.run_on_main_thread(dock::toggle_from_hotkey);
            }
        })
        .build();

    let app = tauri::Builder::default()
        .plugin(shortcuts)
        // Sync commands run on the main thread, where all dock state lives.
        .invoke_handler(tauri::generate_handler![pointer_enter, pointer_leave, frame_presented, ready, backdrop])
        .setup(move |app| {
            let window = WebviewWindowBuilder::new(app, "dock", WebviewUrl::default())
                .title("Zuno dock spike")
                .inner_size(
                    geometry::DOCK.width + 2.0 * geometry::DOCK_PAD,
                    geometry::DOCK.height + geometry::DOCK_PAD,
                )
                .transparent(true)
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .focusable(false)
                .visible(false)
                .build()?;
            let hwnd = HWND(window.hwnd()?.0);
            dock::init(app.handle().clone(), hwnd, cfg)?;
            window.with_webview(|wv| dock::set_controller(wv.controller()))?;
            log!("hotkey: {HOTKEY}; log file: {}", log::path().display());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build app");

    app.run(|_app, event| {
        if let RunEvent::Exit = event {
            dock::shutdown();
        }
    });
}
