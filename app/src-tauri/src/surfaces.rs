//! The hub window (`main`, Mica, activating). It starts hidden and suspended and opens anchored
//! under the dock; the dock itself lives in [`crate::dock`].

use tauri::{
    AppHandle, LogicalSize, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    window::{Effect, EffectsBuilder},
};
use zuno_core::{platform, theme::Material};

use crate::{catalog, dock, hub, state::AppState, webview};

pub const MAIN: &str = "main";

/// v6 "App window" height; the width follows the widgets state (`HubConfig::window_width`).
const MAIN_HEIGHT: f64 = 440.0;

pub fn create_main<R: Runtime>(app: &AppHandle<R>, title: &str, material: Material, width: f64) -> tauri::Result<()> {
    let mut builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(width, MAIN_HEIGHT)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .center()
        .visible(false);
    if material == Material::Mica {
        builder = builder.transparent(true).effects(EffectsBuilder::new().effect(Effect::Mica).build());
    }
    let main = webview::isolate(builder).build()?;
    let _ = main.with_webview(|wv| webview::harden(&wv.controller()));
    platform::hide_accent_border(main.hwnd()?.0 as isize);
    Ok(())
}

/// True when `hwnd` is the main window.
pub fn is_main<R: Runtime>(app: &AppHandle<R>, hwnd: isize) -> bool {
    app.get_webview_window(MAIN).and_then(|w| w.hwnd().ok()).is_some_and(|h| h.0 as isize == hwnd)
}

/// Resizes the main window to the width its widgets state calls for.
pub fn fit_main<R: Runtime>(app: &AppHandle<R>) {
    let Some(main) = app.get_webview_window(MAIN) else { return };
    let width = app.state::<AppState>().main_width();
    let current = main.inner_size().ok().zip(main.scale_factor().ok());
    if current.is_some_and(|(size, scale)| (f64::from(size.width) / scale - width).abs() < 0.5) {
        return;
    }
    let _ = main.set_size(LogicalSize::new(width, MAIN_HEIGHT));
    // Stays anchored under the dock while it grows or shrinks.
    dock::anchor_main(&main);
}

pub fn show_all<R: Runtime>(app: &AppHandle<R>) {
    crate::perf::mark_shown();
    if let Some(main) = app.get_webview_window(MAIN) {
        dock::anchor_main(&main);
        resume(&main);
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
        dock::watch_hub(true);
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
        // The page drops back to the hub view when hidden; the window follows.
        if app.state::<AppState>().set_settings_open(false) {
            fit_main(app);
        }
        suspend(&main);
        dock::watch_hub(false);
    }
    dock::collapse_now();
}

pub fn suspend<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::suspend(&wv.controller()));
}

fn resume<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::resume(&wv.controller()));
}
