//! The app's windows: the hub (`main`, Mica, activating) and the dock (`dock`, notch-shaped,
//! never activates). Both start hidden and suspended; Rust alone decides when they show.

use tauri::{
    AppHandle, LogicalSize, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    window::{Effect, EffectsBuilder},
};
use zuno_core::{
    geometry::{self, DOCK, DOCK_PAD, REGION_MARGIN},
    platform,
    theme::Material,
};

use crate::{catalog, hub, state::AppState, webview};

pub const MAIN: &str = "main";
pub const DOCK_LABEL: &str = "dock";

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
    builder.build()?;
    Ok(())
}

/// Resizes the main window to the width its widgets state calls for, staying centered.
pub fn fit_main(app: &AppHandle) {
    let Some(main) = app.get_webview_window(MAIN) else { return };
    let width = app.state::<AppState>().lock().config.hub.window_width();
    let current = main.inner_size().ok().zip(main.scale_factor().ok());
    if current.is_some_and(|(size, scale)| (f64::from(size.width) / scale - width).abs() < 0.5) {
        return;
    }
    let _ = main.set_size(LogicalSize::new(width, MAIN_HEIGHT));
    let _ = main.center();
}

pub fn create_dock<R: Runtime>(app: &AppHandle<R>, title: &str) -> tauri::Result<()> {
    // DWM backdrops ignore window regions, so the dock never gets Mica: the page paints a solid
    // surface inside the notch and the rest of the window stays transparent.
    let window = WebviewWindowBuilder::new(app, DOCK_LABEL, WebviewUrl::App("dock.html".into()))
        .title(title)
        .inner_size(DOCK.width + 2.0 * DOCK_PAD, DOCK.height + DOCK_PAD)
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
    let hwnd = raw_hwnd(&window)?;
    platform::make_shell_tool_window(hwnd);
    layout_dock(hwnd);
    Ok(())
}

fn raw_hwnd<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<isize> {
    Ok(window.hwnd()?.0 as isize)
}

/// Top centre of the primary monitor at its DPI, clicks outside the notch pass through.
fn layout_dock(hwnd: isize) {
    let monitor = platform::primary_monitor();
    platform::set_topmost_bounds(hwnd, geometry::dock_window_rect(monitor.rect, monitor.scale));
    let offset = geometry::phys(DOCK_PAD, monitor.scale);
    platform::apply_notch_region(hwnd, &DOCK, offset, monitor.scale, REGION_MARGIN);
}

pub fn show_all<R: Runtime>(app: &AppHandle<R>) {
    crate::perf::mark_shown();
    if let Some(dock) = app.get_webview_window(DOCK_LABEL) {
        show_dock(&dock);
    }
    if let Some(main) = app.get_webview_window(MAIN) {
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
    if let Some(dock) = app.get_webview_window(DOCK_LABEL) {
        hide_dock(&dock);
    }
}

/// Raw Win32 show: tao's `show()` would activate the dock and steal focus.
fn show_dock<R: Runtime>(dock: &WebviewWindow<R>) {
    let Ok(hwnd) = raw_hwnd(dock) else { return };
    let _ = dock.with_webview(move |wv| {
        webview::resume(&wv.controller());
        // Monitors or DPI may have changed while hidden; re-layout is cheap.
        layout_dock(hwnd);
        platform::show_no_activate(hwnd);
    });
}

fn hide_dock<R: Runtime>(dock: &WebviewWindow<R>) {
    let Ok(hwnd) = raw_hwnd(dock) else { return };
    let _ = dock.with_webview(move |wv| {
        platform::hide(hwnd);
        webview::suspend(&wv.controller());
    });
}

pub fn suspend<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::suspend(&wv.controller()));
}

fn resume<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::resume(&wv.controller()));
}
