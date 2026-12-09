//! The hub window (`main`, Mica, activating). It starts hidden and suspended and opens anchored
//! under the dock; the dock itself lives in [`crate::dock`].
//!
//! Open, close and width changes are native motion (see [`crate::motion`]): the main window
//! unfolds vertically like a curtain from a thin top strip to its full height (and folds back up
//! on close) without `WS_EX_LAYERED`, keeping Windows 11 DWM drop shadow and live Mica intact on
//! every frame while the page locks its inner stage height to avoid reflow. The window is shown
//! cloaked so WebView2 renders a fresh frame before appearing.
//!
//! The size and position are the user's: the window only grows or shrinks by the widgets panel's
//! width difference, and its placement is saved on hide and restored on the next start.

use std::{
    cell::Cell,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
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
pub const EVENT_MAIN_OPENING: &str = "zuno://main-opening";
pub const EVENT_MAIN_REVEAL: &str = "zuno://main-reveal";
pub const EVENT_MAIN_CLOSING: &str = "zuno://main-closing";
/// A widgets width change finished (or needed no native resize): the page releases its layout.
pub const EVENT_MAIN_RESIZED: &str = "zuno://main-resized";
/// The open curtain unfold finished (or needed no native resize): the page releases its stage height.
pub const EVENT_MAIN_SETTLED: &str = "zuno://main-settled";

/// Launch argument (from the GPUI build until phase 8): open the hub on its Settings view.
pub const ARG_SETTINGS: &str = "--settings";
pub const EVENT_OPEN_SETTINGS: &str = "zuno://open-settings";
/// Settings were asked for; the page takes the request when it is ready.
static SETTINGS_REQUESTED: AtomicBool = AtomicBool::new(false);

/// v6 "App window" workspace (440 px) plus 34 px custom titlebar.
const MAIN_HEIGHT: f64 = 474.0;
const MAIN_MIN_WIDTH: f64 = 580.0;
const MAIN_MIN_HEIGHT: f64 = 400.0;
/// The window unfolds vertically like a curtain from this height and folds back up on close.
const FOLDED_HEIGHT: f64 = 40.0;
const OPEN_DROP: f64 = 10.0;
const CLOSE_TUCK: f64 = 8.0;
/// Longest wait for the page's first frame after a show before revealing anyway.
const PAINT_WAIT: Duration = Duration::from_millis(150);

/// Show / hide motion; a new one cancels the running one.
static VISIBILITY: AtomicU64 = AtomicU64::new(0);
/// Width motion.
static RESIZE: AtomicU64 = AtomicU64::new(0);
/// The close motion is running: the window is still shown but already on its way out.
static HIDING: AtomicBool = AtomicBool::new(false);
/// The saved placement was maximized: the first show maximizes again.
static RESTORE_MAXIMIZED: AtomicBool = AtomicBool::new(false);
/// The open motion of a shown window, waiting for the page's first frame ([`main_painted`]).
static OPEN_GEN: AtomicU64 = AtomicU64::new(0);
#[allow(clippy::type_complexity)]
static PENDING_OPEN: Mutex<Option<(u64, Box<dyn FnOnce() + Send>)>> = Mutex::new(None);
/// Where the window rests once the running open or close motion ends. A motion that interrupts it
/// starts from there, not from the half-moved rect, which made the window creep up.
static RESTING: Mutex<Option<Rect>> = Mutex::new(None);

fn resting() -> std::sync::MutexGuard<'static, Option<Rect>> {
    RESTING.lock().unwrap_or_else(|e| e.into_inner())
}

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
    let Some(rect) = (*resting()).or_else(|| platform::restore_rect(hwnd)) else { return };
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
    // The GPUI build may have edited the config meanwhile.
    if app.state::<AppState>().refresh_config() {
        let _ = app.state::<AppState>().reload_theme();
    }
    // Fresh data for the page that just woke up, and the safety net for missed notifications
    // (a suspended page may miss a theme change; it skips one it already shows).
    let themes = app.state::<AppState>().themes();
    let _ = app.emit_to(MAIN, appearance::EVENT_THEME, appearance::ThemePayload::of(&themes, false));
    hub::emit(app);
    crate::widgets::push_media(app);
    catalog::reconcile_if_stale(app);
}

fn set_min_size<R: Runtime>(app: &AppHandle<R>, main: &WebviewWindow<R>, enabled: bool) {
    if enabled {
        let zoom = app.state::<AppState>().zoom();
        let _ = main.set_min_size(Some(tauri::LogicalSize::new(MAIN_MIN_WIDTH * zoom, MAIN_MIN_HEIGHT * zoom)));
    } else {
        let _ = main.set_min_size(None::<tauri::LogicalSize<f64>>);
    }
}

fn resting_page_height<R: Runtime>(main: &WebviewWindow<R>, hwnd: isize, at: Rect, scale: f64, zoom: f64) -> f64 {
    let frame_h = platform::window_rect(hwnd)
        .zip(main.inner_size().ok())
        .map(|(outer, inner)| (outer.height() - inner.height as i32).max(0))
        .unwrap_or(0);
    ((at.height() - frame_h).max(1) as f64) / (scale * zoom)
}

/// Anchors the window under the dock and opens it as a vertical curtain unfold (from
/// [`FOLDED_HEIGHT`] to full height, decelerating, no overshoot) once the page paints a fresh
/// frame, keeping DWM shadow and Mica live without `WS_EX_LAYERED`.
fn open_motion<R: Runtime>(app: &AppHandle<R>, main: &WebviewWindow<R>, hwnd: isize) {
    let duration = motion::duration(app, "normal");
    let ease = motion::easing(app, "enter");
    platform::set_cloaked(hwnd, true);
    if RESTORE_MAXIMIZED.swap(false, Ordering::SeqCst) {
        let _ = main.maximize();
    }
    if main.is_maximized().unwrap_or(false) {
        VISIBILITY.fetch_add(1, Ordering::SeqCst);
        resume(main);
        let _ = main.show();
        let _ = app.emit_to(MAIN, EVENT_MAIN_OPENING, Option::<f64>::None);
        let open_app = app.clone();
        when_painted(app, move || {
            platform::set_cloaked(hwnd, false);
            let _ = open_app.emit_to(MAIN, EVENT_MAIN_REVEAL, Option::<f64>::None);
            let _ = open_app.emit_to(MAIN, EVENT_MAIN_SETTLED, ());
        });
        return;
    }
    let rect = resting().take().or_else(|| platform::window_rect(hwnd));
    let (Some(rect), Ok(scale)) = (rect, main.scale_factor()) else { return };
    // Under the dock until the user has a placement; then where they left it.
    let placed = app.state::<AppState>().lock().config.main_window.is_some();
    let at = match dock::main_anchor(rect.width()).filter(|_| !placed) {
        Some((left, top)) => Rect { left, top, right: left + rect.width(), bottom: top + rect.height() },
        None => inside(rect, platform::work_area(hwnd)),
    };
    let zoom = app.state::<AppState>().zoom();
    let page_h = resting_page_height(main, hwnd, at, scale, zoom);
    if duration.is_zero() {
        VISIBILITY.fetch_add(1, Ordering::SeqCst);
        set_min_size(app, main, true);
        platform::move_window(hwnd, at);
        resume(main);
        let _ = main.show();
        let _ = app.emit_to(MAIN, EVENT_MAIN_OPENING, Option::<f64>::None);
        let open_app = app.clone();
        when_painted(app, move || {
            platform::set_cloaked(hwnd, false);
            let _ = open_app.emit_to(MAIN, EVENT_MAIN_REVEAL, Option::<f64>::None);
            let _ = open_app.emit_to(MAIN, EVENT_MAIN_SETTLED, ());
        });
        return;
    }
    let start_h = phys(FOLDED_HEIGHT * zoom, scale).min(at.height());
    let drop = phys(OPEN_DROP * zoom, scale);
    *resting() = Some(at);
    set_min_size(app, main, false);
    platform::move_window(
        hwnd,
        Rect { left: at.left, top: at.top - drop, right: at.right, bottom: at.top - drop + start_h },
    );
    resume(main);
    let _ = main.show();
    let _ = app.emit_to(MAIN, EVENT_MAIN_OPENING, Some(page_h));
    let open_app = app.clone();
    when_painted(app, move || {
        platform::set_cloaked(hwnd, false);
        let _ = open_app.emit_to(MAIN, EVENT_MAIN_REVEAL, Some(page_h));
        let done_app = open_app.clone();
        motion::run(
            &open_app,
            &VISIBILITY,
            duration,
            ease,
            move |p| {
                let p = p.clamp(0.0, 1.0);
                let dy = motion::lerp(-drop, 0, p);
                let h = motion::lerp(start_h, at.height(), p);
                platform::move_window(
                    hwnd,
                    Rect { left: at.left, top: at.top + dy, right: at.right, bottom: at.top + dy + h },
                );
            },
            move || {
                resting().take();
                if let Some(main) = done_app.get_webview_window(MAIN) {
                    set_min_size(&done_app, &main, true);
                }
                let _ = done_app.emit_to(MAIN, EVENT_MAIN_SETTLED, ());
            },
        );
    });
}

/// Runs `open` once the page reports a fresh frame, or after [`PAINT_WAIT`] at the latest.
fn when_painted<R: Runtime>(app: &AppHandle<R>, open: impl FnOnce() + Send + 'static) {
    let generation = OPEN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    *PENDING_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((generation, Box::new(open)));
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(PAINT_WAIT);
        let _ = app.run_on_main_thread(move || fire_pending_open(Some(generation)));
    });
}

fn fire_pending_open(expected_gen: Option<u64>) {
    let open = {
        let mut guard = PENDING_OPEN.lock().unwrap_or_else(|e| e.into_inner());
        match (expected_gen, guard.as_ref()) {
            (Some(expected), Some((current, _))) if *current != expected => None,
            _ => guard.take().map(|(_, open)| open),
        }
    };
    if let Some(open) = open {
        open();
    }
}

/// Opens the Settings view of the hub once its page takes the request.
pub fn request_settings<R: Runtime>(app: &AppHandle<R>) {
    SETTINGS_REQUESTED.store(true, Ordering::SeqCst);
    let _ = app.emit_to(MAIN, EVENT_OPEN_SETTINGS, ());
}

/// True once after [`request_settings`].
#[tauri::command]
pub fn take_settings_request() -> bool {
    SETTINGS_REQUESTED.swap(false, Ordering::SeqCst)
}

/// The shown page painted its first fresh frame: the pending open motion starts.
#[tauri::command]
pub fn main_painted() {
    fire_pending_open(None);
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

/// Folds the window vertically like a curtain back toward the dock (keeping DWM shadow and Mica
/// intact without `WS_EX_LAYERED`), then hides and suspends the page.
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
    // A show that has not revealed yet must not reveal after this.
    OPEN_GEN.fetch_add(1, Ordering::SeqCst);
    PENDING_OPEN.lock().unwrap_or_else(|e| e.into_inner()).take();
    let maximized = main.is_maximized().unwrap_or(false);
    let current = platform::window_rect(hwnd);
    let at = resting().take().or(current);
    let (Some(at), Ok(scale)) = (at, main.scale_factor()) else {
        finish_hide(app);
        return;
    };
    let zoom = app.state::<AppState>().zoom();
    let page_h = if maximized { None } else { Some(resting_page_height(&main, hwnd, at, scale, zoom)) };
    let _ = app.emit_to(MAIN, EVENT_MAIN_CLOSING, page_h);
    if !maximized {
        *resting() = Some(at);
        set_min_size(app, &main, false);
    }
    let from = current.unwrap_or(at);
    let start_h = phys(FOLDED_HEIGHT * zoom, scale).min(at.height());
    let tuck = phys(CLOSE_TUCK * zoom, scale);
    let duration = motion::duration(app, "fast");
    let done_app = app.clone();
    motion::run(
        app,
        &VISIBILITY,
        duration,
        motion::easing(app, "exit"),
        move |p| {
            if !maximized {
                let p = p.clamp(0.0, 1.0);
                let top = motion::lerp(from.top, at.top - tuck, p);
                let h = motion::lerp(from.height(), start_h, p);
                platform::move_window(hwnd, Rect { left: at.left, top, right: at.right, bottom: top + h });
            }
        },
        move || {
            if let Some(main) = done_app.get_webview_window(MAIN) {
                let _ = main.hide();
                if !maximized {
                    platform::move_window(hwnd, at);
                    resting().take();
                    set_min_size(&done_app, &main, true);
                }
            }
            // A window hidden before its first fresh frame is still cloaked.
            platform::set_cloaked(hwnd, false);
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
