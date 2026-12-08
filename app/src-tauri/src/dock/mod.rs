//! The dock (M3, S2 approach): a full-width, region-clipped WebView window on the top edge of the
//! primary monitor, a native micro notch as the collapsed state and hover hot zone, and a native
//! click-through shadow window. States: hidden (notch) → expanded; a hover on the notch reveals
//! the dock after a short dwell, a click or the hotkey at once. There is no intermediate stage.
//!
//! The dock window stays shown and its page stays live: collapsing clips it to an empty region.
//! Hiding and suspending it on every collapse made each reveal wait for WebView2 to present fresh
//! frames, so the screen kept the previous frame while the reveal animation already ran.
//!
//! Everything here runs on the UI thread (Win32 callbacks, sync commands, `run_on_main_thread`),
//! so the state lives in a thread-local with plain `Cell`s. Nothing polls: the notch window's
//! mouse move reveals, the page reports pointer enter/leave, WinEvents report window changes.

mod view;

use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
use zuno_core::{
    catalog::lookup::Lookup,
    config::HiddenStyle,
    dock::{
        layered::LayeredWindow,
        media::{self, MediaCommand, MediaInfo},
        notch::{Notch, NotchEvent},
        thumbnails::Thumbnails,
        winevents::{self, Watcher, WinEvent},
    },
    geometry::{
        self, Bitmap, CORNER, DEFAULT_DOCK_WIDTH, DOCK_HEIGHT, DOCK_WINDOW_HEIGHT, DOCK_WINDOW_HEIGHT_RICH, NotchSpec, Rect, SHOULDER, Shadow,
        phys,
    },
    personalize,
    platform::{self, Monitor},
    window::{desktop, identity::AppIdentity},
};

use crate::running::Tracker;
use crate::{appearance, state::AppState, surfaces, webview};
pub use view::DockView;

pub const LABEL: &str = "dock";
pub const EVENT_STATE: &str = "zuno://dock";
pub const EVENT_MODE: &str = "zuno://dock-mode";
pub const EVENT_GEOMETRY: &str = "zuno://dock-geometry";

/// Gap between the dock body and the main window opened from it.
const MAIN_GAP: f64 = 8.0;

/// Resting on the notch this long reveals the dock: a pointer that only crosses the top edge
/// does not open it.
const DWELL_MS: u32 = 60;
/// Pointer left the dock: collapse after this delay unless it came back.
const LEAVE_DELAY_MS: u32 = 400;
/// Micro notch fades to 40 % after this long collapsed (R1).
const IDLE_FADE_MS: u32 = 3000;
const IDLE_OPACITY: f64 = 0.4;
/// Shadow fade-in / fade-out: steps of ~16 ms (8 × 16 ms = 128 ms).
const SHADOW_FADE_STEP_MS: u32 = 16;
const SHADOW_FADE_STEPS: u8 = 8;
/// Hides the window even if the page never reports the end of its exit animation.
const EXIT_FALLBACK_MS: u32 = 550;
/// Coalesces bursts of window events into one rescan.
const RESCAN_DELAY_MS: u32 = 60;
/// Coalesces window events into one Running sets check while the hub shows.
const HUB_RUNNING_DELAY_MS: u32 = 250;

const TIMER_LEAVE: usize = 1;
const TIMER_IDLE_FADE: usize = 2;
const TIMER_SHADOW_FADE: usize = 3;
const TIMER_EXIT: usize = 4;
const TIMER_RESCAN: usize = 5;
const TIMER_HUB_RUNNING: usize = 6;
const TIMER_DWELL: usize = 7;
/// The page draws the anti-aliased shape; the region (hit-testing only) is grown by this much so
/// it never cuts the soft edge.
const REGION_MARGIN: f64 = 2.0;
/// Pointer slack around the drawn shape before it counts as having left.
const POINTER_SLACK: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Hidden,
    Expanded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShadowKind {
    Dock,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The clickable shape the page currently draws, in logical px of the dock window.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeReport {
    /// Which state this shape belongs to; a report for another state is only remembered.
    pub mode: Mode,
    pub left: f64,
    pub spec: NotchSpec,
    /// Shadow to show under the settled shape; `None` while it animates.
    pub shadow: Option<ShadowKind>,
    /// Extra clickable rectangle (the section tooltip).
    pub extra: Option<LogicalRect>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ModePayload {
    mode: Mode,
    /// Revealed by the hotkey: open straight to the expanded dock with no dwell.
    by_hotkey: bool,
    pointer_inside: bool,
}

struct Dock {
    app: AppHandle,
    window: WebviewWindow,
    hwnd: isize,
    notch: Notch,
    shadow: LayeredWindow,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    /// Primary monitor with `scale` = DPI scale × interface zoom: the size of one page pixel.
    monitor: Cell<Monitor>,
    /// Body height in page px: the real taskbar height (v9).
    height: Cell<f64>,
    mode: Cell<Mode>,
    /// Exit animation running; the window is still shown.
    leaving: Cell<bool>,
    /// Revealed by the hotkey: stays until the pointer enters and leaves, or focus moves.
    sticky: Cell<bool>,
    suppressed: Cell<bool>,
    page_ready: Cell<bool>,
    animations: Cell<bool>,
    shapes: RefCell<HashMap<Mode, ShapeReport>>,
    applied: Cell<Option<(ShapeReport, f64)>>,
    notch_key: Cell<(u64, u64, HiddenStyle)>,
    /// The painted notch at full and at idle opacity.
    notch_bitmaps: RefCell<Option<(Bitmap, Bitmap)>>,
    notch_idle: Cell<bool>,
    shadow_cache: RefCell<HashMap<(ShadowKind, u64, u64), Bitmap>>,
    shadow_alpha: Cell<u8>,
    shadow_target: Cell<u8>,
    tracker: RefCell<Tracker>,
    media: RefCell<Option<MediaInfo>>,
    last_view: RefCell<Option<DockView>>,
    /// Cursor position when the notch reappeared: Windows sends a synthetic mouse move to a
    /// window that appears under a still cursor, which must not reveal the dock again.
    parked_cursor: Cell<Option<(i32, i32)>>,
    /// The dwell timer runs for a pointer resting on the notch.
    dwelling: Cell<bool>,
    /// The hub is visible: window events refresh its Running sets.
    hub_watch: Cell<bool>,
    /// Interface size: the page zoom factor. The dock body follows it (its height is the taskbar
    /// height at 100 %), so every page length converts to pixels with `monitor.scale × zoom`.
    zoom: Cell<f64>,
    /// Live window previews of the rich hover card (none while it is closed).
    thumbnails: RefCell<Thumbnails>,
}

thread_local! {
    static DOCK: OnceCell<Dock> = const { OnceCell::new() };
}

static APP: OnceLock<AppHandle> = OnceLock::new();

fn with<R>(f: impl FnOnce(&Dock) -> R) -> Option<R> {
    DOCK.with(|d| d.get().map(f))
}

/// Runs `f` on the UI thread, where the dock state lives.
fn on_main(f: impl FnOnce() + Send + 'static) {
    if let Some(app) = APP.get() {
        let _ = app.run_on_main_thread(f);
    }
}

fn theme_color(app: &AppHandle, key: &str, fallback: [u8; 4]) -> [u8; 4] {
    let state = app.state::<AppState>();
    state.dock_theme().color.get(key).and_then(|v| geometry::parse_hex_color(v)).unwrap_or(fallback)
}

fn shadow_of(app: &AppHandle, kind: ShadowKind) -> Shadow {
    // Offsets and blur kept subtle for depth; colors come from the theme.
    match kind {
        ShadowKind::Dock => {
            Shadow { offset_y: 12.0, blur: 32.0, color: theme_color(app, "shadowDock", [0, 0, 0, 0x2B]) }
        }
    }
}

/// Creates the dock window (hidden), the notch and the shadow, and starts the event sources.
pub fn create(app: &AppHandle, title: &str) -> tauri::Result<()> {
    let monitor = platform::primary_monitor();
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("dock.html".into()))
        .title(title)
        .inner_size(monitor.rect.width() as f64 / monitor.scale, window_height_of(&app.state::<AppState>()))
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false);
    let window = webview::isolate(builder).build()?;
    let hwnd = window.hwnd()?.0 as isize;
    platform::prepare_dock_window(hwnd);
    let notch = Notch::create(on_notch_event).map_err(|e| tauri::Error::Anyhow(e.into()))?;
    let shadow = LayeredWindow::create(windows_core::w!("ZunoDockShadow"), true, None)
        .map_err(|e| tauri::Error::Anyhow(e.into()))?;
    let _ = APP.set(app.clone());
    let zoom = app.state::<AppState>().zoom();
    let dock = Dock {
        app: app.clone(),
        window,
        hwnd,
        notch,
        shadow,
        controller: RefCell::new(None),
        monitor: Cell::new(monitor),
        height: Cell::new(DOCK_HEIGHT),
        mode: Cell::new(Mode::Hidden),
        leaving: Cell::new(false),
        sticky: Cell::new(false),
        suppressed: Cell::new(false),
        page_ready: Cell::new(false),
        animations: Cell::new(app.state::<AppState>().animations()),
        shapes: RefCell::new(HashMap::new()),
        applied: Cell::new(None),
        notch_key: Cell::new((0, 0, HiddenStyle::MicroNotch)),
        notch_bitmaps: RefCell::new(None),
        notch_idle: Cell::new(false),
        shadow_cache: RefCell::new(HashMap::new()),
        shadow_alpha: Cell::new(0),
        shadow_target: Cell::new(0),
        tracker: RefCell::new(Tracker::default()),
        media: RefCell::new(None),
        last_view: RefCell::new(None),
        parked_cursor: Cell::new(None),
        dwelling: Cell::new(false),
        hub_watch: Cell::new(false),
        zoom: Cell::new(zoom),
        thumbnails: RefCell::new(Thumbnails::default()),
    };
    DOCK.with(|d| d.set(dock).ok());
    with(|d| {
        let _ = d.window.with_webview(move |wv| {
            webview::harden(&wv.controller());
            webview::set_low_memory(&wv.controller(), true);
            webview::set_zoom(&wv.controller(), zoom);
            with(|d| *d.controller.borrow_mut() = Some(wv.controller()));
        });
    });
    layout();
    with(|d| {
        platform::clear_region(d.hwnd);
        platform::show_no_activate(d.hwnd);
    });
    winevents::install(on_win_event);
    let media_app = app.clone();
    media::start(move |info| {
        crate::widgets::media_changed(&media_app, info.clone());
        on_main(move || set_media(info));
    });
    if auto_hide() {
        show_notch();
    } else {
        reveal(Mode::Expanded, true);
    }
    Ok(())
}

fn auto_hide() -> bool {
    with(|d| d.app.state::<AppState>().lock().config.dock.auto_hide).unwrap_or(true)
}

/// Window height in page px: taller only while the rich hover card is on, so the plain dock keeps
/// its small transparent surface.
fn window_height_of(state: &AppState) -> f64 {
    if state.lock().config.dock.rich_card { DOCK_WINDOW_HEIGHT_RICH } else { DOCK_WINDOW_HEIGHT }
}

fn window_height() -> f64 {
    with(|d| window_height_of(&d.app.state::<AppState>())).unwrap_or(DOCK_WINDOW_HEIGHT)
}

fn edge_reveal() -> bool {
    with(|d| d.app.state::<AppState>().lock().config.dock.edge_reveal).unwrap_or(true)
}

/// Places the dock window on the primary monitor, matches the taskbar height and repaints the
/// notch for its DPI.
fn layout() {
    with(|d| {
        let screen = platform::primary_monitor();
        let monitor = Monitor { scale: screen.scale * d.zoom.get(), ..screen };
        d.monitor.set(monitor);
        let height = geometry::dock_height(platform::taskbar_thickness(), screen.scale);
        if d.height.replace(height) != height {
            let _ = d.app.emit_to(LABEL, EVENT_GEOMETRY, geometry_payload());
        }
        let m = monitor.rect;
        let height = phys(window_height_of(&d.app.state::<AppState>()), monitor.scale);
        platform::set_topmost_bounds(d.hwnd, Rect { left: m.left, top: m.top, right: m.right, bottom: m.top + height });
        d.notch_key.set((0, 0, HiddenStyle::MicroNotch));
        d.shadow_cache.borrow_mut().clear();
        d.applied.set(None);
    });
    paint_notch();
    match with(|d| (d.mode.get(), d.shapes.borrow().get(&d.mode.get()).copied())) {
        Some((Mode::Hidden, _)) => with(|d| platform::clear_region(d.hwnd)).unwrap_or(()),
        Some((_, Some(report))) => apply_shape(report),
        _ => {}
    }
}

/// Width of the expanded body: the notch band (hot zone) is as wide as the dock it reveals.
fn band_width() -> f64 {
    with(|d| d.shapes.borrow().get(&Mode::Expanded).map(|s| s.spec.width)).flatten().unwrap_or(DEFAULT_DOCK_WIDTH)
}

fn hidden_style() -> HiddenStyle {
    with(|d| d.app.state::<AppState>().lock().config.dock.hidden_style).unwrap_or_default()
}

fn paint_notch() {
    let width = band_width();
    let style = hidden_style();
    with(|d| {
        let monitor = d.monitor.get();
        let key = (width.to_bits(), monitor.scale.to_bits(), style);
        if d.notch_key.get() == key {
            return;
        }
        d.notch_key.set(key);
        let bmp = match style {
            HiddenStyle::MicroNotch => {
                let fill = theme_color(&d.app, "surfaceNotch", [0xF3, 0xF3, 0xF3, 0xCC]);
                let shadow =
                    Shadow { offset_y: 1.0, blur: 3.0, color: theme_color(&d.app, "shadowNotch", [0, 0, 0, 0x1A]) };
                geometry::micro_notch_bitmap(monitor.scale, width, fill, &shadow)
            }
            HiddenStyle::Hairline => geometry::hairline_bitmap(
                monitor.scale,
                width,
                theme_color(&d.app, "notchHairline", [0x1A, 0x1A, 0x1A, 0x40]),
            ),
            HiddenStyle::Invisible => geometry::edge_band_bitmap(monitor.scale, width),
        };
        let idle = geometry::faded(&bmp, IDLE_OPACITY);
        *d.notch_bitmaps.borrow_mut() = Some((bmp, idle));
        present_notch(d);
    });
}

/// Puts the full or the idle notch bitmap on screen. The idle fade is a repaint, not a window
/// alpha: a window alpha would drop the invisible edge band to alpha 0 and make it click-through,
/// so after a few idle seconds only the visible shape would still reveal the dock.
fn present_notch(d: &Dock) {
    let bitmaps = d.notch_bitmaps.borrow();
    let Some((full, idle)) = bitmaps.as_ref() else { return };
    let bmp = if d.notch_idle.get() { idle } else { full };
    let m = d.monitor.get().rect;
    let x = m.left + (m.width() - bmp.width) / 2;
    if let Err(e) = d.notch.window().update(x, m.top, bmp, 255) {
        eprintln!("dock notch paint failed: {e:?}");
    }
}

fn show_notch() {
    with(|d| {
        if d.suppressed.get() {
            return;
        }
        d.parked_cursor.set(platform::cursor_pos());
        if d.notch_idle.replace(false) {
            present_notch(d);
        }
        d.notch.window().show(None);
        d.notch.set_timer(TIMER_IDLE_FADE, IDLE_FADE_MS);
    });
}

/// A topmost window activated later stacks above the notch and would swallow the hover: put the
/// shown notch back on top whenever the foreground changes.
fn raise_notch() {
    with(|d| {
        if d.mode.get() == Mode::Hidden && !d.leaving.get() && !d.suppressed.get() {
            // The z-order change sends a synthetic move to a still cursor (see `parked_cursor`).
            d.parked_cursor.set(platform::cursor_pos());
            d.notch.window().raise();
        }
    });
}

fn hide_notch() {
    with(|d| {
        d.notch.kill_timer(TIMER_IDLE_FADE);
        d.notch.window().hide();
    });
}

/// Region and shadow for the shape the page draws now.
fn apply_shape(report: ShapeReport) {
    with(|d| {
        let scale = d.monitor.get().scale;
        if d.applied.get() == Some((report, scale)) {
            return;
        }
        let previous_shadow = d.applied.get().and_then(|(r, _)| r.shadow.map(|k| (k, r.spec.width, r.left)));
        d.applied.set(Some((report, scale)));
        let offset = phys(report.left, scale);
        let extra = report.extra.map(|r| Rect {
            left: phys(r.x, scale),
            top: phys(r.y, scale),
            right: phys(r.x + r.width, scale),
            bottom: phys(r.y + r.height, scale),
        });
        platform::apply_notch_region(d.hwnd, &report.spec, offset, scale, REGION_MARGIN, extra);
        match report.shadow {
            Some(kind) if previous_shadow != Some((kind, report.spec.width, report.left)) => {
                show_shadow(d, kind, &report.spec, offset)
            }
            Some(_) => {}
            None => {
                if d.animations.get() {
                    fade_out_shadow(d);
                } else {
                    hide_shadow(d);
                }
            }
        }
    });
}

fn show_shadow(d: &Dock, kind: ShadowKind, spec: &NotchSpec, offset: i32) {
    let monitor = d.monitor.get();
    let key = (kind, spec.width.to_bits(), monitor.scale.to_bits());
    let mut cache = d.shadow_cache.borrow_mut();
    let bmp =
        cache.entry(key).or_insert_with(|| geometry::shadow_bitmap(spec, monitor.scale, &shadow_of(&d.app, kind)));
    d.shadow_target.set(255);
    let current = d.shadow_alpha.get();
    let fade = d.animations.get() && current < 255;
    let alpha = if fade { current } else { 255 };
    let m = monitor.rect;
    if let Err(e) = d.shadow.update(m.left + offset + bmp.left, m.top + bmp.top, bmp, alpha) {
        eprintln!("dock shadow paint failed: {e:?}");
        return;
    }
    d.shadow.show(Some(d.hwnd));
    d.shadow_alpha.set(alpha);
    if fade {
        d.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
    }
}

fn fade_out_shadow(d: &Dock) {
    if !d.animations.get() || d.shadow_alpha.get() == 0 {
        hide_shadow(d);
        return;
    }
    d.shadow_target.set(0);
    d.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
}

fn hide_shadow(d: &Dock) {
    d.notch.kill_timer(TIMER_SHADOW_FADE);
    d.shadow.hide();
    d.shadow_alpha.set(0);
    d.shadow_target.set(0);
}

fn step_shadow_fade() {
    with(|d| {
        let target = d.shadow_target.get();
        let step = 255 / SHADOW_FADE_STEPS + 1;
        if target > 0 {
            let alpha = d.shadow_alpha.get().saturating_add(step);
            d.shadow_alpha.set(alpha);
            d.shadow.set_alpha(alpha);
            if alpha < 255 {
                d.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
            }
        } else {
            let alpha = d.shadow_alpha.get().saturating_sub(step);
            d.shadow_alpha.set(alpha);
            if alpha == 0 {
                d.shadow.hide();
            } else {
                d.shadow.set_alpha(alpha);
                d.notch.set_timer(TIMER_SHADOW_FADE, SHADOW_FADE_STEP_MS);
            }
        }
    });
}

fn emit_mode(by_hotkey: bool) {
    with(|d| {
        let payload = ModePayload { mode: d.mode.get(), by_hotkey, pointer_inside: pointer_over_dock() };
        let _ = d.app.emit_to(LABEL, EVENT_MODE, payload);
    });
}

/// Rebuilds the page state; pushed only while the dock is visible (a suspended page gets the
/// fresh state on its next reveal instead).
fn push_state(force: bool) {
    let Some((visible, view)) = with(|d| (d.mode.get() != Mode::Hidden || d.leaving.get(), build_view(d))) else {
        return;
    };
    with(|d| {
        let mut last = d.last_view.borrow_mut();
        if (force || visible) && last.as_ref() != Some(&view) {
            let _ = d.app.emit_to(LABEL, EVENT_STATE, view.clone());
            *last = Some(view);
        }
    });
}

fn build_view(d: &Dock) -> DockView {
    let state = d.app.state::<AppState>();
    view::build(&state, &d.tracker.borrow(), winevents::foreground(), d.media.borrow().as_ref(), d.animations.get())
}

/// Shows the dock in `mode`. `sticky` (hotkey) reveals do not auto-hide until the pointer has
/// been inside once.
fn reveal(mode: Mode, sticky: bool) {
    let Some(was) = with(|d| {
        if d.suppressed.get() && !sticky {
            return None;
        }
        let was = d.mode.get();
        if was == mode && !d.leaving.get() {
            return None;
        }
        d.mode.set(mode);
        d.sticky.set(sticky || (d.sticky.get() && was != Mode::Hidden));
        d.notch.kill_timer(TIMER_EXIT);
        Some((was, d.leaving.replace(false)))
    })
    .flatten() else {
        return;
    };
    let (was, leaving) = was;
    if was == Mode::Hidden && !leaving {
        hide_notch();
        set_low_memory(false);
        with(|d| {
            winevents::watch_windows(Watcher::Dock, true);
            d.tracker.borrow_mut().rescan();
            d.last_view.borrow_mut().take();
        });
        // Before the page has measured itself: the default body, centred like the page does.
        let default = with(|d| {
            let monitor = d.monitor.get();
            let (shoulder, corner) = shape();
            let spec = NotchSpec { shoulder, corner, ..NotchSpec::dock_with(DEFAULT_DOCK_WIDTH, d.height.get()) };
            let left = geometry::centred_left(monitor.rect.width(), spec.width, monitor.scale);
            ShapeReport { mode, left, spec, shadow: None, extra: None }
        })
        .expect("dock exists");
        let report = with(|d| d.shapes.borrow().get(&mode).copied()).flatten().unwrap_or(default);
        apply_shape(ShapeReport { shadow: None, ..report });
    } else if let Some(report) = with(|d| d.shapes.borrow().get(&mode).copied()).flatten() {
        apply_shape(ShapeReport { shadow: None, ..report });
    }
    // Also re-asserts the z-order over other topmost windows.
    with(|d| platform::show_no_activate(d.hwnd));
    push_state(true);
    emit_mode(sticky);
    with(|d| {
        d.notch.kill_timer(TIMER_DWELL);
        if !sticky {
            // Collapse again if the pointer never enters the dock.
            d.notch.set_timer(TIMER_LEAVE, LEAVE_DELAY_MS);
        }
    });
}

/// Starts collapsing: the page plays its exit animation and reports back (or the fallback fires).
fn collapse(animate: bool) {
    let Some(animate) = with(|d| {
        if d.mode.get() == Mode::Hidden {
            return None;
        }
        d.mode.set(Mode::Hidden);
        d.sticky.set(false);
        d.notch.kill_timer(TIMER_LEAVE);
        d.notch.kill_timer(TIMER_DWELL);
        let animate = animate && d.animations.get() && d.page_ready.get();
        if animate {
            fade_out_shadow(d);
        } else {
            hide_shadow(d);
        }
        d.leaving.set(animate);
        if animate {
            d.notch.set_timer(TIMER_EXIT, EXIT_FALLBACK_MS);
        }
        Some(animate)
    })
    .flatten() else {
        return;
    };
    if !animate {
        finish_collapse();
    }
    emit_mode(false);
}

fn finish_collapse() {
    let done = with(|d| {
        if d.mode.get() != Mode::Hidden {
            return false;
        }
        d.leaving.set(false);
        d.notch.kill_timer(TIMER_EXIT);
        platform::clear_region(d.hwnd);
        hide_shadow(d);
        d.thumbnails.borrow_mut().clear();
        d.applied.set(None);
        winevents::watch_windows(Watcher::Dock, false);
        true
    })
    .unwrap_or(false);
    if done {
        show_notch();
        set_low_memory(true);
    }
}

fn set_low_memory(low: bool) {
    if let Some(c) = with(|d| d.controller.borrow().clone()).flatten() {
        webview::set_low_memory(&c, low);
    }
}

/// The pointer is on the shape the dock shows now (with a little slack). Geometry, not
/// `WindowFromPoint`: another topmost window or a region update in flight must not make a
/// pointer that sits on the dock count as gone.
fn pointer_over_dock() -> bool {
    with(|d| {
        let Some((x, y)) = platform::cursor_pos() else { return false };
        let Some((report, _)) = d.applied.get() else { return false };
        let monitor = d.monitor.get();
        let (m, scale) = (monitor.rect, monitor.scale);
        let slack = phys(POINTER_SLACK, scale);
        let left = m.left + phys(report.left, scale) - slack;
        let right = m.left + phys(report.left + report.spec.width, scale) + slack;
        let bottom = m.top + phys(report.spec.height, scale) + slack;
        let on_shape = x >= left && x < right && y >= m.top && y < bottom;
        let on_extra = report.extra.is_some_and(|r| {
            let (l, t) = (m.left + phys(r.x, scale), m.top + phys(r.y, scale));
            x >= l && x < l + phys(r.width, scale) && y >= t && y < t + phys(r.height, scale)
        });
        on_shape || on_extra
    })
    .unwrap_or(false)
}

/// The pointer still rests on the notch window (the band along the edge plus the notch).
fn pointer_over_notch() -> bool {
    with(|d| {
        let (Some((x, y)), Some(r)) = (platform::cursor_pos(), platform::window_rect(d.notch.window().raw())) else {
            return false;
        };
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    })
    .unwrap_or(false)
}

fn on_notch_event(event: NotchEvent) {
    match event {
        NotchEvent::Hover => {
            if !edge_reveal() {
                return;
            }
            let parked = with(|d| d.parked_cursor.get().is_some() && d.parked_cursor.get() == platform::cursor_pos());
            if parked == Some(true) {
                return;
            }
            with(|d| {
                d.parked_cursor.set(None);
                // Armed once per visit: further moves on the notch do not restart the dwell.
                if d.mode.get() == Mode::Hidden && !d.dwelling.replace(true) {
                    d.notch.set_timer(TIMER_DWELL, DWELL_MS);
                }
            });
        }
        NotchEvent::Click => {
            if with(|d| d.mode.get() != Mode::Expanded).unwrap_or(false) {
                reveal(Mode::Expanded, false);
            }
        }
        NotchEvent::Timer(TIMER_DWELL) => {
            let hidden = with(|d| {
                d.dwelling.set(false);
                d.mode.get() == Mode::Hidden
            })
            .unwrap_or(false);
            if hidden && pointer_over_notch() {
                reveal(Mode::Expanded, false);
            }
        }
        NotchEvent::Timer(TIMER_LEAVE) => {
            if auto_hide() && !pointer_over_dock() && !with(|d| d.sticky.get()).unwrap_or(false) {
                collapse(true);
            }
        }
        NotchEvent::Timer(TIMER_IDLE_FADE) => with(|d| {
            d.notch_idle.set(true);
            present_notch(d);
        })
        .unwrap_or(()),
        NotchEvent::Timer(TIMER_SHADOW_FADE) => step_shadow_fade(),
        NotchEvent::Timer(TIMER_EXIT) => finish_collapse(),
        NotchEvent::Timer(TIMER_RESCAN) => {
            with(|d| d.tracker.borrow_mut().rescan());
            // Also covers foreground changes, which leave the window list as it was.
            push_state(false);
        }
        NotchEvent::Timer(TIMER_HUB_RUNNING) => {
            if let Some(app) = with(|d| d.app.clone()) {
                crate::sets::refresh_running(&app);
            }
        }
        NotchEvent::Timer(_) => {}
        NotchEvent::DisplayChanged => layout(),
        NotchEvent::AnimationSettingChanged => {
            // "Follow Windows" motion re-resolves the theme's motion tokens; the dock follows in
            // `apply_theme`.
            if let Some(app) = with(|d| d.app.clone()) {
                appearance::system_mode_changed(&app);
            }
        }
        NotchEvent::ColorModeChanged => {
            if let Some(app) = with(|d| d.app.clone()) {
                appearance::system_mode_changed(&app);
            }
        }
    }
}

fn on_win_event(event: WinEvent) {
    match event {
        WinEvent::Foreground(hwnd) => {
            check_fullscreen(hwnd);
            raise_notch();
            let ours = with(|d| hwnd == d.hwnd || surfaces::is_main(&d.app, hwnd)).unwrap_or(true);
            if !ours && with(|d| d.sticky.get() && d.mode.get() != Mode::Hidden).unwrap_or(false) && auto_hide() {
                collapse(true);
            }
            // The active indicator follows the foreground window.
            schedule_rescan();
        }
        WinEvent::ForegroundMoved(hwnd) => check_fullscreen(hwnd),
        WinEvent::ForegroundGone => check_fullscreen(winevents::foreground()),
        WinEvent::WindowsChanged => {
            schedule_rescan();
            with(|d| {
                if d.hub_watch.get() {
                    d.notch.set_timer(TIMER_HUB_RUNNING, HUB_RUNNING_DELAY_MS);
                }
            });
        }
    }
}

/// The hub shows (or hides): keep its Running sets current from window events meanwhile.
/// Callable from any thread.
pub fn watch_hub(on: bool) {
    on_main(move || {
        with(|d| {
            d.hub_watch.set(on);
            if !on {
                d.notch.kill_timer(TIMER_HUB_RUNNING);
            }
        });
        winevents::watch_windows(Watcher::Hub, on);
    });
}

fn schedule_rescan() {
    with(|d| {
        if d.mode.get() != Mode::Hidden {
            d.notch.set_timer(TIMER_RESCAN, RESCAN_DELAY_MS);
        }
    });
}

fn check_fullscreen(hwnd: isize) {
    let Some(fullscreen) = with(|d| {
        let enabled = d.app.state::<AppState>().lock().config.dock.hide_on_fullscreen;
        enabled && winevents::covers_monitor(hwnd, d.monitor.get().rect)
    }) else {
        return;
    };
    let changed = with(|d| d.suppressed.replace(fullscreen) != fullscreen).unwrap_or(false);
    if !changed {
        return;
    }
    if fullscreen {
        collapse(false);
        hide_notch();
        // Nothing of Zuno stays over a fullscreen app, not even the empty dock window.
        with(|d| platform::hide(d.hwnd));
    } else if with(|d| d.mode.get() == Mode::Hidden).unwrap_or(false) {
        with(|d| platform::show_no_activate(d.hwnd));
        if auto_hide() {
            show_notch();
        } else {
            reveal(Mode::Expanded, true);
        }
    }
}

fn set_media(info: Option<MediaInfo>) {
    let changed = with(|d| {
        let mut media = d.media.borrow_mut();
        let changed = *media != info;
        *media = info;
        changed
    })
    .unwrap_or(false);
    if changed {
        push_state(false);
    }
}

/// Hotkey: expanded dock on, or collapse it. Callable from any thread.
pub fn toggle_from_hotkey() {
    on_main(|| {
        if with(|d| d.mode.get() == Mode::Hidden).unwrap_or(false) {
            reveal(Mode::Expanded, true);
        } else {
            collapse(true);
        }
    });
}

/// Collapses when the main window hides, unless the pointer is still resting on the dock
/// (e.g. clicking the Z button to toggle the main window).
pub fn collapse_now() {
    if !auto_hide() {
        return;
    }
    if pointer_over_dock() {
        with(|d| d.sticky.set(false));
        return;
    }
    collapse(true);
}

/// Where the main window opens: under the dock, centred on the dock's monitor (top-left corner of
/// a window `outer_width` physical px wide).
pub fn main_anchor(outer_width: i32) -> Option<(i32, i32)> {
    let monitor = with(|d| d.monitor.get())?;
    let m = monitor.rect;
    let height = with(|d| d.height.get())?;
    Some((m.left + (m.width() - outer_width) / 2, m.top + phys(height + MAIN_GAP, monitor.scale)))
}

/// Top edge (physical px) of a main window anchored under the dock at interface zoom `zoom`.
pub fn main_anchor_top(zoom: f64) -> Option<i32> {
    let (monitor, height, current) = with(|d| (d.monitor.get(), d.height.get(), d.zoom.get()))?;
    let screen_scale = monitor.scale / current;
    Some(monitor.rect.top + phys(height + MAIN_GAP, screen_scale * zoom))
}

/// The page loaded: a dock that is still collapsed can be suspended now.
pub fn on_page_ready() {
    with(|d| d.page_ready.set(true));
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockGeometry {
    shoulder: f64,
    corner: f64,
    height: f64,
    window_height: f64,
    notch: NotchSpec,
}

/// `(shoulder, corner)` of the expanded dock in the current theme (its corner style).
fn shape() -> (f64, f64) {
    with(|d| personalize::dock_shape(&d.app.state::<AppState>().dock_theme())).unwrap_or((SHOULDER, CORNER))
}

pub fn geometry_payload() -> DockGeometry {
    let (shoulder, corner) = shape();
    DockGeometry {
        shoulder,
        corner,
        height: with(|d| d.height.get()).unwrap_or(DOCK_HEIGHT),
        window_height: window_height(),
        notch: geometry::MICRO,
    }
}

// ---- Commands (sync: they run on the UI thread) ----------------------------------------------

#[tauri::command]
pub fn dock_state() -> Option<DockView> {
    with(|d| {
        let view = build_view(d);
        *d.last_view.borrow_mut() = Some(view.clone());
        view
    })
}

/// The current state, for a page that loaded after the last mode event.
#[tauri::command]
pub fn dock_mode() -> Option<Mode> {
    with(|d| d.mode.get())
}

#[tauri::command]
pub fn dock_shape(report: ShapeReport) -> Result<(), String> {
    if !report.spec.is_sane() || !report.left.is_finite() {
        return Err("invalid dock shape".into());
    }
    let (current, band_changed) = with(|d| {
        let mut shapes = d.shapes.borrow_mut();
        let band_changed = report.mode == Mode::Expanded
            && shapes.get(&Mode::Expanded).map(|s| s.spec.width) != Some(report.spec.width);
        shapes.insert(report.mode, report);
        (d.mode.get() == report.mode, band_changed)
    })
    .unwrap_or((false, false));
    if current {
        apply_shape(report);
    }
    if band_changed {
        paint_notch();
    }
    Ok(())
}

#[tauri::command]
pub fn dock_pointer(inside: bool) {
    with(|d| {
        if inside {
            d.notch.kill_timer(TIMER_LEAVE);
            // A hotkey reveal auto-hides like a hover reveal once the pointer has been inside.
            d.sticky.set(false);
        } else if d.mode.get() != Mode::Hidden {
            d.notch.set_timer(TIMER_LEAVE, LEAVE_DELAY_MS);
        }
    });
    if inside && with(|d| d.leaving.get()).unwrap_or(false) {
        // Came back during the exit animation.
        reveal(Mode::Expanded, false);
    }
}

/// The page finished its exit animation.
#[tauri::command]
pub fn dock_collapsed() {
    if with(|d| d.leaving.get()).unwrap_or(false) {
        finish_collapse();
    }
}

#[tauri::command]
pub fn dock_switch(app: AppHandle, state: tauri::State<'_, AppState>, section: String) {
    state.edit_config(|c| c.dock.active_section = Some(section));
    let _ = app;
    with(|d| d.tracker.borrow_mut().rescan());
    push_state(false);
}

/// Launches an item, or focuses its window when it is already running (minimizes it when it is
/// already the foreground window, like the taskbar).
#[tauri::command]
pub fn dock_activate(app: AppHandle, state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let item = state.find_item(&id).ok_or_else(|| format!("unknown item {id}"))?;
    let identity = {
        let inner = state.lock();
        AppIdentity::of(&item, &Lookup::new(&inner.apps))
    };
    let window = identity.and_then(|identity| {
        with(|d| {
            let mut tracker = d.tracker.borrow_mut();
            tracker.rescan();
            tracker.window_of(&identity)
        })
        .flatten()
    });
    match window {
        Some(w) if desktop::is_window(w) => {
            if w == winevents::foreground() {
                desktop::minimize(w);
            } else {
                desktop::activate(w);
            }
            Ok(())
        }
        _ => {
            // ShellExecute can block on slow shell extensions: keep the UI thread free.
            std::thread::spawn(move || match zuno_core::launch::launch(&item) {
                Ok(()) => {
                    app.state::<AppState>().record_recent(&item);
                    crate::hub::emit(&app);
                }
                Err(e) => eprintln!("dock launch {} failed: {e}", item.name),
            });
            Ok(())
        }
    }
}

/// Mark / "Open Zuno": toggles the main window anchored under the dock.
#[tauri::command]
pub fn dock_open_main(app: AppHandle) {
    surfaces::toggle_main(&app);
}

#[tauri::command]
pub fn dock_media(command: MediaCommand) {
    std::thread::spawn(move || media::command(command));
}

/// Validates by registering first; the saved hotkey only changes if Windows accepted it.
#[tauri::command]
pub fn set_dock_hotkey(app: AppHandle, state: tauri::State<'_, AppState>, accelerator: String) -> Result<(), String> {
    let previous = state.lock().config.dock.hotkey.clone();
    if let Err(e) = crate::hotkey::register_dock(&app, &accelerator) {
        let _ = crate::hotkey::register_dock(&app, &previous);
        return Err(e);
    }
    state.edit_config(|c| c.dock.hotkey = accelerator);
    crate::hub::emit(&app);
    Ok(())
}

/// Dock options changed in Settings: repaint the hidden state, re-check fullscreen and follow
/// auto-hide right away. Callable from any thread.
pub fn apply_settings() {
    on_main(|| {
        let resized = with(|d| {
            let m = d.monitor.get();
            let want = phys(window_height(), m.scale);
            platform::window_rect(d.hwnd).is_some_and(|r| r.bottom - r.top != want)
        })
        .unwrap_or(false);
        if resized {
            layout();
            with(|d| {
                let _ = d.app.emit_to(LABEL, EVENT_GEOMETRY, geometry_payload());
            });
        }
        with(|d| d.notch_key.set((0, 0, HiddenStyle::MicroNotch)));
        paint_notch();
        check_fullscreen(winevents::foreground());
        let Some((mode, suppressed)) = with(|d| (d.mode.get(), d.suppressed.get())) else { return };
        if suppressed {
            return;
        }
        if !auto_hide() && mode == Mode::Hidden {
            reveal(Mode::Expanded, true);
        } else if auto_hide() && mode != Mode::Hidden && !pointer_over_dock() {
            collapse(true);
        }
        push_state(false);
    });
}

/// The dock theme changed: repaint the notch and the shadow in its colors. Callable from any
/// thread.
pub fn apply_theme() {
    on_main(|| {
        with(|d| {
            d.notch_key.set((0, 0, HiddenStyle::MicroNotch));
            d.shadow_cache.borrow_mut().clear();
            d.animations.set(d.app.state::<AppState>().animations());
            // The corner style may have changed the shape: the page re-reports it.
            let _ = d.app.emit_to(LABEL, EVENT_GEOMETRY, geometry_payload());
        });
        push_state(false);
        paint_notch();
        let current = with(|d| d.applied.take().map(|(report, _)| report)).flatten();
        if let Some(report) = current {
            // Forget the shown shadow so the same shape repaints it in the new color.
            with(hide_shadow);
            apply_shape(report);
        }
    });
}

/// Interface size changed: zoom the page and re-lay out the window, notch, region and shadow at
/// the new size. Callable from any thread.
pub fn apply_zoom(zoom: f64) {
    on_main(move || {
        let changed = with(|d| {
            let changed = d.zoom.replace(zoom) != zoom;
            if changed && let Some(c) = d.controller.borrow().as_ref() {
                webview::set_zoom(c, zoom);
            }
            changed
        })
        .unwrap_or(false);
        if changed {
            layout();
            // The page re-reports its shape for the new viewport width.
            with(|d| {
                let _ = d.app.emit_to(LABEL, EVENT_GEOMETRY, geometry_payload());
            });
        }
    });
}

/// Config or catalog changed: refresh a visible dock.
pub fn refresh() {
    on_main(|| push_state(false));
}

// ---- Rich hover card (v12 T5) -------------------------------------------------------------------

/// An open window of a dock app, for the rich card.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    hwnd: isize,
    title: String,
}

/// A window preview to draw, in page px of the dock window.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSlot {
    hwnd: isize,
    rect: LogicalRect,
}

/// The item and its open windows (topmost first), freshly rescanned.
fn item_windows(state: &AppState, id: &str) -> Result<(zuno_core::config::Item, Vec<isize>), String> {
    let item = state.find_item(id).ok_or_else(|| format!("unknown item {id}"))?;
    let identity = {
        let inner = state.lock();
        AppIdentity::of(&item, &Lookup::new(&inner.apps))
    };
    let windows = identity
        .and_then(|identity| {
            with(|d| {
                let mut tracker = d.tracker.borrow_mut();
                tracker.rescan();
                tracker.windows_of(&identity)
            })
        })
        .unwrap_or_default();
    Ok((item, windows))
}

#[tauri::command]
pub fn dock_windows(state: tauri::State<'_, AppState>, id: String) -> Result<Vec<WindowInfo>, String> {
    let (_, windows) = item_windows(&state, &id)?;
    Ok(windows
        .into_iter()
        .map(|hwnd| WindowInfo { hwnd, title: zuno_core::placement::native::title(hwnd) })
        .collect())
}

/// Shows live previews of tracked windows at the given places (an empty list removes them).
#[tauri::command]
pub fn dock_previews(previews: Vec<PreviewSlot>) {
    with(|d| {
        let mut thumbnails = d.thumbnails.borrow_mut();
        if previews.is_empty() || d.mode.get() == Mode::Hidden {
            thumbnails.clear();
            return;
        }
        let scale = d.monitor.get().scale;
        let tracker = d.tracker.borrow();
        let sources: Vec<(isize, Rect)> = previews
            .iter()
            .filter(|p| tracker.tracks(p.hwnd) && p.rect.width > 0.0 && p.rect.height > 0.0)
            .map(|p| {
                let r = p.rect;
                let rect = Rect {
                    left: phys(r.x, scale),
                    top: phys(r.y, scale),
                    right: phys(r.x + r.width, scale),
                    bottom: phys(r.y + r.height, scale),
                };
                (p.hwnd, rect)
            })
            .collect();
        thumbnails.show(d.hwnd, &sources);
    });
}

#[tauri::command]
pub fn dock_focus_window(hwnd: isize) {
    let tracked = with(|d| d.tracker.borrow().tracks(hwnd)).unwrap_or(false);
    if tracked && desktop::is_window(hwnd) {
        desktop::activate(hwnd);
    }
}

/// Starts another instance of the item (a new window for most apps).
#[tauri::command]
pub fn dock_new_window(app: AppHandle, state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let item = state.find_item(&id).ok_or_else(|| format!("unknown item {id}"))?;
    std::thread::spawn(move || match zuno_core::launch::launch(&item) {
        Ok(()) => {
            app.state::<AppState>().record_recent(&item);
            crate::hub::emit(&app);
        }
        Err(e) => eprintln!("dock launch {} failed: {e}", item.name),
    });
    Ok(())
}

/// Asks every open window of the item to close.
#[tauri::command]
pub fn dock_close_windows(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let (_, windows) = item_windows(&state, &id)?;
    with(|d| d.thumbnails.borrow_mut().clear());
    windows.into_iter().for_each(desktop::close);
    Ok(())
}
