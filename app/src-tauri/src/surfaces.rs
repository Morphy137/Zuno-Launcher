//! The hub window (`main`, Mica, activating). It starts hidden and suspended and opens anchored
//! under the dock; the dock itself lives in [`crate::dock`].
//!
//! Open, close and width changes are native motion (see [`crate::motion`]): the whole window
//! (Mica backdrop included) fades and rises through the layered alpha, which CSS alone cannot do,
//! while the page scales its content in step.
//!
//! The size and position are the user's: the window only grows or shrinks by the widgets panel's
//! width difference, and its placement is saved on hide and restored on the next start.

use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use zuno_core::{
    config::MainWindow,
    geometry::{Rect, phys},
    platform,
    theme::Theme,
};

use crate::{appearance, catalog, dock, hub, motion, state::AppState, webview};

pub const MAIN: &str = "main";
pub const EVENT_MAIN_CLOSING: &str = "zuno://main-closing";
/// A widgets width change finished (or needed no native resize): the page releases its layout.
pub const EVENT_MAIN_RESIZED: &str = "zuno://main-resized";

/// v6 "App window" workspace (440 px) plus 34 px custom titlebar.
const MAIN_HEIGHT: f64 = 474.0;
const MAIN_MIN_WIDTH: f64 = 580.0;
const MAIN_MIN_HEIGHT: f64 = 400.0;
/// The window drops smoothly down from the dock while opening and tucks back up while closing.
const OPEN_DROP: f64 = 12.0;
const CLOSE_TUCK: f64 = 10.0;

/// Show / hide motion; a new one cancels the running one.
static VISIBILITY: AtomicU64 = AtomicU64::new(0);
/// Width motion.
static RESIZE: AtomicU64 = AtomicU64::new(0);
/// The close motion is running: the window is still shown but already on its way out.
static HIDING: AtomicBool = AtomicBool::new(false);
/// The saved placement was maximized: the first show maximizes again.
static RESTORE_MAXIMIZED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Where the running width motion of the main window ends (UI thread); none at rest.
    static RESIZE_TARGET: Cell<Option<Rect>> = const { Cell::new(None) };
}

pub fn create_main<R: Runtime>(app: &AppHandle<R>, title: &str, theme: &Theme) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let zoom = state.zoom();
    let saved = state.lock().config.main_window;
    // Always transparent: a live theme switch can move between a DWM backdrop and a solid surface.
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(state.default_main_width(), MAIN_HEIGHT * zoom)
        .min_inner_size(MAIN_MIN_WIDTH * zoom, MAIN_MIN_HEIGHT * zoom)
        .decorations(false)
        .resizable(true)
        .maximizable(true)
        .minimizable(true)
        .skip_taskbar(false)
        .center()
        .transparent(true)
        .visible(false);
    let main = webview::isolate(builder).build()?;
    if let (Some(saved), Some(hwnd), Ok(scale)) = (saved, raw(&main), main.scale_factor()) {
        let min = (phys(MAIN_MIN_WIDTH * zoom, scale), phys(MAIN_MIN_HEIGHT * zoom, scale));
        restore_placement(hwnd, saved, scale, min);
        RESTORE_MAXIMIZED.store(saved.maximized, Ordering::SeqCst);
    }
    appearance::apply_material(&main, theme);
    let _ = main.with_webview(move |wv| {
        webview::harden(&wv.controller());
        webview::set_zoom(&wv.controller(), zoom);
    });
    Ok(())
}

/// Puts the window where it was saved, its size converted to the current display scale and the
/// whole window kept inside the nearest work area (a monitor may be gone since).
/// `min` is the smallest client size (physical px): a programmatic move does not enforce it.
fn restore_placement(hwnd: isize, saved: MainWindow, scale: f64, min: (i32, i32)) {
    let ratio = if saved.scale > 0.0 { scale / saved.scale } else { 1.0 };
    let size = |v: i32| (f64::from(v) * ratio).round() as i32;
    let (width, height) = (size(saved.width).max(min.0), size(saved.height).max(min.1));
    platform::move_window(hwnd, Rect { left: saved.x, top: saved.y, right: saved.x + width, bottom: saved.y + height });
    if let Some(rect) = platform::window_rect(hwnd) {
        platform::move_window(hwnd, inside(rect, platform::work_area(hwnd)));
    }
}

/// `rect` moved (and shrunk only if it must) to fit inside `work`.
fn inside(rect: Rect, work: Rect) -> Rect {
    let (width, height) = (rect.width().min(work.width()), rect.height().min(work.height()));
    let left = rect.left.min(work.right - width).max(work.left);
    let top = rect.top.min(work.bottom - height).max(work.top);
    Rect { left, top, right: left + width, bottom: top + height }
}

/// Remembers where the user left the window (restore bounds when maximized), for the next start.
fn save_placement<R: Runtime>(app: &AppHandle<R>) {
    let Some(main) = app.get_webview_window(MAIN) else { return };
    let (Some(hwnd), Ok(scale)) = (raw(&main), main.scale_factor()) else { return };
    let Some(rect) = platform::restore_rect(hwnd) else { return };
    let placement = Some(MainWindow {
        x: rect.left,
        y: rect.top,
        width: rect.width(),
        height: rect.height(),
        scale,
        maximized: main.is_maximized().unwrap_or(false),
    });
    let state = app.state::<AppState>();
    if state.lock().config.main_window != placement {
        state.edit_config(|c| c.main_window = placement);
    }
}

/// Saves the placement before Zuno quits.
pub fn before_exit<R: Runtime>(app: &AppHandle<R>) {
    if app.get_webview_window(MAIN).is_some_and(|m| m.is_visible().unwrap_or(false)) {
        save_placement(app);
    }
}

/// Interface size changed from `from` to `to` (zoom factors): the page zooms, the window keeps its
/// left and top edges and scales its size (clamped to the work area) with the width motion.
pub fn rescale_main<R: Runtime>(app: &AppHandle<R>, from: f64, to: f64) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let Some(main) = app.get_webview_window(MAIN) else { return };
        let _ = main.with_webview(move |wv| webview::set_zoom(&wv.controller(), to));
        let _ = main.set_min_size(Some(tauri::LogicalSize::new(MAIN_MIN_WIDTH * to, MAIN_MIN_HEIGHT * to)));
        if main.is_maximized().unwrap_or(false) {
            return;
        }
        let (Some(hwnd), Ok(scale), Ok(inner)) = (raw(&main), main.scale_factor(), main.inner_size()) else {
            return;
        };
        let Some(from_rect) = platform::window_rect(hwnd) else { return };
        let frame_w = from_rect.width() - inner.width as i32;
        let frame_h = from_rect.height() - inner.height as i32;
        let work = platform::work_area(hwnd);
        // Through whole page pixels, so repeated size changes never drift the size.
        let page_w = (f64::from(inner.width) / (scale * from)).round();
        let outer_w = (phys(page_w * to, scale) + frame_w).min(work.width());
        let page_h = f64::from(inner.height) / (scale * from);
        let page_h = if (page_h - MAIN_HEIGHT).abs() < 1.5 { MAIN_HEIGHT } else { page_h.round() };
        let outer_h = (phys(page_h * to, scale) + frame_h).min(work.height());
        let left = from_rect.left.min(work.right - outer_w).max(work.left);
        // A window anchored under the dock stays anchored to the dock's new height.
        let anchored = dock::main_anchor_top(from).is_some_and(|top| (top - from_rect.top).abs() <= 2);
        let top = if anchored { dock::main_anchor_top(to).unwrap_or(from_rect.top) } else { from_rect.top };
        let top = top.min(work.bottom - outer_h).max(work.top);
        let target = Rect { left, top, right: left + outer_w, bottom: top + outer_h };
        let visible = main.is_visible().unwrap_or(false) && !HIDING.load(Ordering::SeqCst);
        let duration = if visible { motion::duration(&app, "normal") } else { Default::default() };
        // This motion replaces a running width motion, which then never ends.
        RESIZE_TARGET.set(None);
        motion::run(
            &app,
            &RESIZE,
            duration,
            motion::easing(&app, "enter"),
            move |p| {
                let p = p.clamp(0.0, 1.0);
                platform::move_window(
                    hwnd,
                    Rect {
                        left: motion::lerp(from_rect.left, target.left, p),
                        top: motion::lerp(from_rect.top, target.top, p),
                        right: motion::lerp(from_rect.right, target.right, p),
                        bottom: motion::lerp(from_rect.bottom, target.bottom, p),
                    },
                );
            },
            || {},
        );
    });
}

/// True when `hwnd` is the main window.
pub fn is_main<R: Runtime>(app: &AppHandle<R>, hwnd: isize) -> bool {
    app.get_webview_window(MAIN).and_then(|w| w.hwnd().ok()).is_some_and(|h| h.0 as isize == hwnd)
}

fn raw<R: Runtime>(window: &WebviewWindow<R>) -> Option<isize> {
    window.hwnd().ok().map(|h| h.0 as isize)
}

/// Grows (or shrinks, for a negative `delta`) the main window by `delta` logical px: one native
/// motion of the right edge, the left edge where the user left it. Only when the work area has no
/// room does the left edge move, in the same motion. The page has already laid out the final
/// content anchored left; it releases that layout on [`EVENT_MAIN_RESIZED`].
pub fn resize_main_by<R: Runtime>(app: &AppHandle<R>, delta: f64) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let done_app = app.clone();
        let done = move || {
            let _ = done_app.emit_to(MAIN, EVENT_MAIN_RESIZED, ());
        };
        let Some(main) = app.get_webview_window(MAIN) else { return };
        let (Some(hwnd), Ok(scale)) = (raw(&main), main.scale_factor()) else { return done() };
        let Some(from) = platform::window_rect(hwnd).filter(|_| delta != 0.0) else { return done() };
        // A maximized window keeps filling the screen; the page reflows inside it.
        if main.is_maximized().unwrap_or(false) {
            return done();
        }
        // A toggle during the previous motion adds to where that motion was heading, not to the
        // half-way width, so quick toggles never drift the size.
        let base = RESIZE_TARGET.get().unwrap_or(from);
        let work = platform::work_area(hwnd);
        let width = (base.width() + phys(delta, scale)).min(work.width());
        let left = base.left.min(work.right - width).max(work.left);
        let to = Rect { left, top: from.top, right: left + width, bottom: from.bottom };
        RESIZE_TARGET.set(Some(to));
        let done = move || {
            RESIZE_TARGET.set(None);
            done();
        };
        let visible = main.is_visible().unwrap_or(false) && !HIDING.load(Ordering::SeqCst);
        let duration = if visible { motion::duration(&app, "fast") } else { Default::default() };
        motion::run(
            &app,
            &RESIZE,
            duration,
            motion::easing(&app, "enter"),
            move |p| {
                let p = p.clamp(0.0, 1.0);
                let (l, r) = (motion::lerp(from.left, to.left, p), motion::lerp(from.right, to.right, p));
                platform::move_window(hwnd, Rect { left: l, right: r, ..to });
            },
            done,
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
        if let Some(hwnd) = raw(&main) {
            zuno_core::window::desktop::activate(hwnd);
        }
        let _ = main.set_focus();
        dock::watch_hub(true);
        app.state::<AppState>().set_hub_visible(true);
    }
    // Fresh data for the page that just woke up, and the safety net for missed notifications
    // (a suspended page may miss a theme change; it skips one it already shows).
    let theme = app.state::<AppState>().window_theme();
    let _ = app.emit_to(MAIN, appearance::EVENT_THEME, appearance::ThemePayload::of(&theme, false));
    hub::emit(app);
    crate::widgets::push_media(app);
    catalog::reconcile_if_stale(app);
}

/// Anchors the window under the dock and opens it: whole-window fade plus a bounce drop from the dock.
fn open_motion<R: Runtime>(app: &AppHandle<R>, main: &WebviewWindow<R>, hwnd: isize) {
    let duration = motion::duration(app, "normal");
    if RESTORE_MAXIMIZED.swap(false, Ordering::SeqCst) {
        platform::set_window_alpha(hwnd, Some(0));
        let _ = main.maximize();
    }
    if main.is_maximized().unwrap_or(false) {
        if !duration.is_zero() {
            platform::set_window_alpha(hwnd, Some(0));
        }
        resume(main);
        let _ = main.show();
        motion::run(
            app,
            &VISIBILITY,
            duration,
            motion::easing(app, "bounce"),
            move |p| {
                let alpha = (p.clamp(0.0, 1.0) * 255.0).round() as u8;
                platform::set_window_alpha(hwnd, Some(alpha));
            },
            move || platform::set_window_alpha(hwnd, None),
        );
        return;
    }
    let (Some(rect), Ok(scale)) = (platform::window_rect(hwnd), main.scale_factor()) else { return };
    // Under the dock until the user has a placement; then where they left it.
    let placed = app.state::<AppState>().lock().config.main_window.is_some();
    let at = match dock::main_anchor(rect.width()).filter(|_| !placed) {
        Some((left, top)) => Rect { left, top, right: left + rect.width(), bottom: top + rect.height() },
        None => inside(rect, platform::work_area(hwnd)),
    };
    let drop = phys(OPEN_DROP * app.state::<AppState>().zoom(), scale);
    if !duration.is_zero() {
        platform::set_window_alpha(hwnd, Some(0));
        platform::move_window(hwnd, Rect { top: at.top - drop, bottom: at.bottom - drop, ..at });
    } else {
        platform::move_window(hwnd, at);
    }
    resume(main);
    let _ = main.show();
    motion::run(
        app,
        &VISIBILITY,
        duration,
        motion::easing(app, "bounce"),
        move |p| {
            let dy = motion::lerp(-drop, 0, p);
            platform::move_window(hwnd, Rect { top: at.top + dy, bottom: at.bottom + dy, ..at });
            let alpha = (p.clamp(0.0, 1.0) * 255.0).round() as u8;
            platform::set_window_alpha(hwnd, Some(alpha));
        },
        move || platform::set_window_alpha(hwnd, None),
    );
}

/// Hotkey / Z-button behavior: hide when the main window is up and not minimized, otherwise open
/// or restore Zuno to the front.
pub fn toggle_main<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let main = app.get_webview_window(MAIN);
        let visible = main.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
        let minimized = main.as_ref().and_then(|w| w.is_minimized().ok()).unwrap_or(false);
        if visible && !minimized && !HIDING.load(Ordering::SeqCst) {
            hide_now(&app);
        } else {
            show_now(&app);
        }
    });
}

pub fn minimize_main<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if let Some(main) = app.get_webview_window(MAIN) {
            let _ = main.minimize();
        }
    });
}

pub fn toggle_maximize_main<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(main) = app.get_webview_window(MAIN) else { return false };
    let maximized = main.is_maximized().unwrap_or(false);
    if maximized {
        let _ = main.unmaximize();
    } else {
        let _ = main.maximize();
    }
    !maximized
}

pub fn is_main_maximized<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(MAIN).and_then(|m| m.is_maximized().ok()).unwrap_or(false)
}

pub fn hide_all<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || hide_now(&app));
}

/// Closes with a fast fade and an upward tuck back toward the dock, then hides and suspends the page.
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
    let _ = app.emit_to(MAIN, EVENT_MAIN_CLOSING, ());
    let maximized = main.is_maximized().unwrap_or(false);
    let (Some(at), Ok(scale)) = (platform::window_rect(hwnd), main.scale_factor()) else { return };
    let tuck = phys(CLOSE_TUCK * app.state::<AppState>().zoom(), scale);
    let done_app = app.clone();
    motion::run(
        app,
        &VISIBILITY,
        motion::duration(app, "fast"),
        motion::easing(app, "exit"),
        move |p| {
            if !maximized {
                let dy = motion::lerp(0, -tuck, p);
                platform::move_window(hwnd, Rect { top: at.top + dy, bottom: at.bottom + dy, ..at });
            }
            let alpha = ((1.0 - p).clamp(0.0, 1.0) * 255.0).round() as u8;
            platform::set_window_alpha(hwnd, Some(alpha));
        },
        move || {
            if let Some(main) = done_app.get_webview_window(MAIN) {
                let _ = main.hide();
            }
            if !maximized {
                platform::move_window(hwnd, at);
            }
            platform::set_window_alpha(hwnd, None);
            finish_hide(&done_app);
        },
    );
}

fn finish_hide<R: Runtime>(app: &AppHandle<R>) {
    HIDING.store(false, Ordering::SeqCst);
    if let Some(main) = app.get_webview_window(MAIN) {
        save_placement(app);
        suspend(&main);
        dock::watch_hub(false);
        app.state::<AppState>().set_hub_visible(false);
    }
}

pub fn suspend<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::suspend(&wv.controller()));
}

fn resume<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|wv| webview::resume(&wv.controller()));
}
