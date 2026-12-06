//! The hub window (`main`, Mica, activating). It starts hidden and suspended and opens anchored
//! under the dock; the dock itself lives in [`crate::dock`].

use tauri::{
    AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    window::{Effect, EffectsBuilder},
};
use zuno_core::theme::Material;

use crate::{catalog, dock, hub, webview};

pub const MAIN: &str = "main";

/// v6 "App window" frame: 860x440 (Pinned column 580 + widgets panel 279).
const MAIN_WIDTH: f64 = 860.0;
const MAIN_HEIGHT: f64 = 440.0;

pub fn create_main<R: Runtime>(app: &AppHandle<R>, title: &str, material: Material) -> tauri::Result<()> {
    let mut builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(MAIN_WIDTH, MAIN_HEIGHT)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .center()
        .visible(false);
    if material == Material::Mica {
        builder = builder.transparent(true).effects(EffectsBuilder::new().effect(Effect::Mica).build());
    }
    builder.build()?;
    Ok(())
}

/// True when `hwnd` is the main window.
pub fn is_main<R: Runtime>(app: &AppHandle<R>, hwnd: isize) -> bool {
    app.get_webview_window(MAIN).and_then(|w| w.hwnd().ok()).is_some_and(|h| h.0 as isize == hwnd)
}

pub fn show_all<R: Runtime>(app: &AppHandle<R>) {
    crate::perf::mark_shown();
    if let Some(main) = app.get_webview_window(MAIN) {
        dock::anchor_main(&main);
        resume(&main);
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    // Fresh data for the page that just woke up, and the safety net for missed notifications.
    hub::emit(app);
    catalog::reconcile_if_stale(app);
}

/// Hotkey behavior: hide when the main window is up, otherwise bring Zuno up.
pub fn toggle_main<R: Runtime>(app: &AppHandle<R>) {
    let visible = app.get_webview_window(MAIN).and_then(|w| w.is_visible().ok()).unwrap_or(false);
    if visible {
        hide_all(app);
    } else {
        show_all(app);
    }
}

pub fn hide_all<R: Runtime>(app: &AppHandle<R>) {
    if let Some(main) = app.get_webview_window(MAIN) {
        let _ = main.hide();
        suspend(&main);
    }
    dock::collapse_now();
}

pub fn suspend<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::suspend(&wv.controller()));
}

fn resume<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::resume(&wv.controller()));
}
