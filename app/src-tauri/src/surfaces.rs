//! The hub window (`main`, Mica, activating). It starts hidden and suspended and opens anchored
//! under the dock; the dock itself lives in [`crate::dock`].
//!
//! Open, close and width changes are native motion (see [`crate::motion`]): the whole window
//! (Mica backdrop included) fades and rises through the layered alpha, which CSS alone cannot do,
//! while the page scales its content in step.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use zuno_core::{
    geometry::{Rect, phys},
    platform,
    theme::Theme,
};

use crate::{appearance, catalog, dock, hub, motion, state::AppState, webview};

pub const MAIN: &str = "main";

/// v6 "App window" height; the width follows the widgets state (`HubConfig::window_width`).
const MAIN_HEIGHT: f64 = 440.0;
/// The window rises this far while it opens and sinks this far while it closes (logical px).
const OPEN_RISE: f64 = 8.0;
const CLOSE_SINK: f64 = 4.0;

/// Show / hide motion; a new one cancels the running one.
static VISIBILITY: AtomicU64 = AtomicU64::new(0);
/// Width motion.
static RESIZE: AtomicU64 = AtomicU64::new(0);
/// The close motion is running: the window is still shown but already on its way out.
static HIDING: AtomicBool = AtomicBool::new(false);

pub fn create_main<R: Runtime>(app: &AppHandle<R>, title: &str, theme: &Theme, width: f64) -> tauri::Result<()> {
    // Always transparent: a live theme switch can move between a DWM backdrop and a solid surface.
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(width, MAIN_HEIGHT)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .center()
        .transparent(true)
        .visible(false);
    let main = webview::isolate(builder).build()?;
    appearance::apply_material(&main, theme);
    let _ = main.with_webview(|wv| webview::harden(&wv.controller()));
    platform::hide_accent_border(main.hwnd()?.0 as isize);
    Ok(())
}

/// True when `hwnd` is the main window.
pub fn is_main<R: Runtime>(app: &AppHandle<R>, hwnd: isize) -> bool {
    app.get_webview_window(MAIN).and_then(|w| w.hwnd().ok()).is_some_and(|h| h.0 as isize == hwnd)
}

fn raw<R: Runtime>(window: &WebviewWindow<R>) -> Option<isize> {
    window.hwnd().ok().map(|h| h.0 as isize)
}

/// Resizes the main window to the width its widgets state calls for. The left edge stays where
/// the user left the window (clamped to the work area) and the width animates.
pub fn fit_main<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let Some(main) = app.get_webview_window(MAIN) else { return };
        let (Some(hwnd), Ok(scale), Ok(inner)) = (raw(&main), main.scale_factor(), main.inner_size()) else {
            return;
        };
        let Some(from) = platform::window_rect(hwnd) else { return };
        let width = app.state::<AppState>().main_width();
        let frame = from.width() - inner.width as i32;
        let outer = phys(width, scale) + frame;
        if outer == from.width() {
            return;
        }
        let work = platform::work_area(hwnd);
        let left = from.left.min(work.right - outer).max(work.left);
        let to = Rect { left, top: from.top, right: left + outer, bottom: from.bottom };
        let visible = main.is_visible().unwrap_or(false) && !HIDING.load(Ordering::SeqCst);
        let duration = if visible { motion::duration(&app, "normal") } else { Default::default() };
        let ease = motion::easing(&app, "standard");
        motion::run(
            &app,
            &RESIZE,
            duration,
            ease,
            move |p| {
                let (l, r) = (motion::lerp(from.left, to.left, p), motion::lerp(from.right, to.right, p));
                platform::move_window(hwnd, Rect { left: l, right: r, ..to });
            },
            || {},
        );
    });
}

pub fn show_all<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || show_now(&app));
}

fn show_now<R: Runtime>(app: &AppHandle<R>) {
    crate::perf::mark_shown();
    if let Some(main) = app.get_webview_window(MAIN) {
        let was_shown = main.is_visible().unwrap_or(false) && !HIDING.swap(false, Ordering::SeqCst);
        if !was_shown && let Some(hwnd) = raw(&main) {
            open_motion(app, &main, hwnd);
        }
        let _ = main.unminimize();
        let _ = main.set_focus();
        dock::watch_hub(true);
    }
    // Fresh data for the page that just woke up, and the safety net for missed notifications
    // (a suspended page may miss a theme change; it skips one it already shows).
    let theme = app.state::<AppState>().window_theme();
    let _ = app.emit_to(MAIN, appearance::EVENT_THEME, appearance::ThemePayload::of(&theme, false));
    hub::emit(app);
    catalog::reconcile_if_stale(app);
}

/// Anchors the window under the dock and opens it: whole-window fade plus an 8 px rise.
fn open_motion<R: Runtime>(app: &AppHandle<R>, main: &WebviewWindow<R>, hwnd: isize) {
    let (Some(rect), Ok(scale)) = (platform::window_rect(hwnd), main.scale_factor()) else { return };
    let (left, top) = dock::main_anchor(rect.width()).unwrap_or((rect.left, rect.top));
    let at = Rect { left, top, right: left + rect.width(), bottom: top + rect.height() };
    let duration = motion::duration(app, "normal");
    let rise = phys(OPEN_RISE, scale);
    if !duration.is_zero() {
        platform::set_window_alpha(hwnd, Some(0));
        platform::move_window(hwnd, Rect { top: at.top + rise, bottom: at.bottom + rise, ..at });
    } else {
        platform::move_window(hwnd, at);
    }
    resume(main);
    let _ = main.show();
    motion::run(
        app,
        &VISIBILITY,
        duration,
        motion::easing(app, "enter"),
        move |p| {
            let dy = motion::lerp(rise, 0, p);
            platform::move_window(hwnd, Rect { top: at.top + dy, bottom: at.bottom + dy, ..at });
            platform::set_window_alpha(hwnd, Some((p * 255.0).round() as u8));
        },
        move || platform::set_window_alpha(hwnd, None),
    );
}

/// Hotkey behavior: hide when the main window is up, otherwise bring Zuno up.
pub fn toggle_main<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let visible = app.get_webview_window(MAIN).and_then(|w| w.is_visible().ok()).unwrap_or(false);
        if visible && !HIDING.load(Ordering::SeqCst) {
            hide_now(&app);
        } else {
            show_now(&app);
        }
    });
}

pub fn hide_all<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || hide_now(&app));
}

/// Closes with a faster fade and a short sink, then hides and suspends the page.
fn hide_now<R: Runtime>(app: &AppHandle<R>) {
    dock::collapse_now();
    let Some(main) = app.get_webview_window(MAIN) else { return };
    let (Some(hwnd), true) = (raw(&main), main.is_visible().unwrap_or(false)) else {
        finish_hide(app);
        return;
    };
    if HIDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let (Some(at), Ok(scale)) = (platform::window_rect(hwnd), main.scale_factor()) else { return };
    let sink = phys(CLOSE_SINK, scale);
    let done_app = app.clone();
    motion::run(
        app,
        &VISIBILITY,
        motion::duration(app, "fast"),
        // Standard, not exit, easing: an accelerating fade reads as a pop on a large window.
        motion::easing(app, "standard"),
        move |p| {
            let dy = motion::lerp(0, sink, p);
            platform::move_window(hwnd, Rect { top: at.top + dy, bottom: at.bottom + dy, ..at });
            platform::set_window_alpha(hwnd, Some(((1.0 - p) * 255.0).round() as u8));
        },
        move || {
            if let Some(main) = done_app.get_webview_window(MAIN) {
                let _ = main.hide();
            }
            platform::move_window(hwnd, at);
            platform::set_window_alpha(hwnd, None);
            finish_hide(&done_app);
        },
    );
}

fn finish_hide<R: Runtime>(app: &AppHandle<R>) {
    HIDING.store(false, Ordering::SeqCst);
    if let Some(main) = app.get_webview_window(MAIN) {
        // The page drops back to the hub view when hidden; the window follows.
        if app.state::<AppState>().set_settings_open(false) {
            fit_main(app);
        }
        suspend(&main);
        dock::watch_hub(false);
    }
}

pub fn suspend<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::suspend(&wv.controller()));
}

fn resume<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::resume(&wv.controller()));
}
