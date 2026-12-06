//! Dock state machine. Everything runs on the main (UI) thread: Win32 callbacks, sync Tauri
//! commands and the global-shortcut handler, so plain `Cell`s are enough.

use std::{
    cell::{Cell, OnceCell, RefCell},
    sync::atomic::Ordering,
    time::Instant,
};

use tauri::{AppHandle, Emitter};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SetWindowRgn, HMONITOR,
        MONITORINFO, MONITOR_DEFAULTTOPRIMARY, RGN_OR,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::*,
    },
};

use crate::{
    config::{Backdrop, Config},
    fullscreen, geometry, hotzone, log, webview,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trigger {
    Hover,
    Hotkey,
}

#[derive(Clone, Copy, Default)]
struct Layout {
    monitor: HMONITOR,
    monitor_rect: RECT,
}

struct Dock {
    app: AppHandle,
    cfg: Config,
    dock: HWND,
    hot: HWND,
    layout: Cell<Layout>,
    shown: Cell<bool>,
    suppressed: Cell<bool>,
    revealed_at: Cell<Option<Instant>>,
    token: Cell<u32>,
    controller: RefCell<Option<ICoreWebView2Controller>>,
}

thread_local! {
    static DOCK: OnceCell<Dock> = const { OnceCell::new() };
}

fn with<R>(f: impl FnOnce(&Dock) -> R) -> Option<R> {
    DOCK.with(|d| d.get().map(f))
}

pub fn init(app: AppHandle, dock: HWND, cfg: Config) -> windows::core::Result<()> {
    unsafe {
        // Tao already sets WS_EX_NOACTIVATE (focusable=false) and WS_EX_TOPMOST; TOOLWINDOW also
        // removes it from Alt+Tab. Tao rewrites GWL_EXSTYLE when its own flags change, so after
        // this point the window must only be shown/hidden through raw Win32 calls.
        let ex = GetWindowLongPtrW(dock, GWL_EXSTYLE) as u32;
        let ex = (ex | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST).0) & !WS_EX_APPWINDOW.0;
        SetWindowLongPtrW(dock, GWL_EXSTYLE, ex as isize);
    }
    apply_backdrop(dock, cfg.backdrop);
    let hot = hotzone::create(cfg.hover)?;
    let state = Dock {
        app,
        cfg,
        dock,
        hot,
        layout: Cell::new(Layout::default()),
        shown: Cell::new(false),
        suppressed: Cell::new(false),
        revealed_at: Cell::new(None),
        token: Cell::new(0),
        controller: RefCell::new(None),
    };
    DOCK.with(|d| d.set(state).ok());
    log!("config: {cfg:?}");
    relayout();
    fullscreen::install();
    if cfg.start_shown {
        reveal(Trigger::Hotkey);
    } else if !with(|d| d.suppressed.get()).unwrap_or(false) {
        show_hot(true);
    }
    Ok(())
}

pub fn shutdown() {
    with(|d| hotzone::destroy(d.hot));
}

pub fn set_controller(controller: ICoreWebView2Controller) {
    with(|d| *d.controller.borrow_mut() = Some(controller));
}

fn controller() -> Option<ICoreWebView2Controller> {
    with(|d| d.controller.borrow().clone()).flatten()
}

fn apply_backdrop(hwnd: HWND, backdrop: Backdrop) {
    use window_vibrancy::*;
    let handle = HwndHandle(hwnd);
    let result = match backdrop {
        Backdrop::None => return,
        Backdrop::Mica => apply_mica(&handle, Some(false)),
        Backdrop::Tabbed => apply_tabbed(&handle, Some(false)),
        Backdrop::Acrylic => apply_acrylic(&handle, Some((243, 243, 243, 96))),
        Backdrop::Blur => apply_blur(&handle, Some((243, 243, 243, 96))),
        Backdrop::LegacyAcrylic => {
            let ok = unsafe { legacy_acrylic(hwnd, 0x60F3F3F3) };
            log!("backdrop {backdrop:?}: SetWindowCompositionAttribute ok={ok}");
            return;
        }
    };
    log!("backdrop {backdrop:?}: {result:?}");
}

/// Undocumented Windows 10 accent API (ACCENT_ENABLE_ACRYLICBLURBEHIND), still present on 11.
unsafe fn legacy_acrylic(hwnd: HWND, abgr: u32) -> bool {
    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        gradient: u32,
        animation: u32,
    }
    #[repr(C)]
    struct CompositionData {
        attribute: u32,
        data: *mut std::ffi::c_void,
        size: usize,
    }
    type SetWca = unsafe extern "system" fn(HWND, *mut CompositionData) -> i32;
    use windows::{
        core::s,
        Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA},
    };
    let Ok(user32) = LoadLibraryA(s!("user32.dll")) else { return false };
    let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else { return false };
    let set: SetWca = std::mem::transmute(proc);
    let mut policy = AccentPolicy { state: 4, flags: 2, gradient: abgr, animation: 0 };
    let mut data = CompositionData {
        attribute: 19, // WCA_ACCENT_POLICY
        data: &mut policy as *mut _ as *mut _,
        size: size_of::<AccentPolicy>(),
    };
    set(hwnd, &mut data) != 0
}

struct HwndHandle(HWND);

impl raw_window_handle::HasWindowHandle for HwndHandle {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let raw = raw_window_handle::Win32WindowHandle::new(
            std::num::NonZeroIsize::new(self.0 .0 as isize).ok_or(raw_window_handle::HandleError::Unavailable)?,
        );
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw.into()) })
    }
}

pub fn monitor_rect(monitor: HMONITOR) -> Option<RECT> {
    with(|d| {
        let l = d.layout.get();
        (l.monitor == monitor).then_some(l.monitor_rect)
    })
    .flatten()
}

pub fn is_collapsed() -> bool {
    with(|d| !d.shown.get() && !d.suppressed.get()).unwrap_or(false)
}

/// Positions the dock and the hot zone at the top centre of the primary monitor for its DPI.
pub fn relayout() {
    with(|d| unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi_x, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let scale = dpi_x as f64 / 96.0;
        let mon = info.rcMonitor;
        d.layout.set(Layout { monitor, monitor_rect: mon });

        let w = geometry::phys(geometry::DOCK.width + 2.0 * geometry::DOCK_PAD, scale);
        let h = geometry::phys(geometry::DOCK.height + geometry::DOCK_PAD, scale);
        let x = mon.left + (mon.right - mon.left - w) / 2;
        let _ = SetWindowPos(d.dock, Some(HWND_TOPMOST), x, mon.top, w, h, SWP_NOACTIVATE);
        if d.cfg.region {
            apply_region(d.dock, scale);
        }
        if let Err(e) = hotzone::layout(d.hot, mon, scale, geometry::DOCK.width) {
            log!("hot zone layout failed: {e:?}");
        }
        log!(
            "layout: monitor {}x{} @ {}%, dock {}x{} at ({x},{})",
            mon.right - mon.left,
            mon.bottom - mon.top,
            dpi_x * 100 / 96,
            w,
            h,
            mon.top
        );
    });
}

unsafe fn apply_region(hwnd: HWND, scale: f64) {
    let ox = geometry::phys(geometry::DOCK_PAD, scale);
    let spans = geometry::DOCK.region_spans(scale, geometry::REGION_MARGIN);
    let region = CreateRectRgn(0, 0, 0, 0);
    for (row, x0, x1) in spans {
        let span = CreateRectRgn(ox + x0, row, ox + x1, row + 1);
        CombineRgn(Some(region), Some(region), Some(span), RGN_OR);
        let _ = DeleteObject(span.into());
    }
    // The system owns the region after a successful call.
    if SetWindowRgn(hwnd, Some(region), true) == 0 {
        let _ = DeleteObject(region.into());
    }
}

fn show_hot(visible: bool) {
    with(|d| unsafe {
        if visible {
            let _ = SetWindowPos(
                d.hot,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            let _ = ShowWindow(d.hot, SW_HIDE);
        }
    });
}

pub fn reveal(trigger: Trigger) {
    let Some((dock, mitigations)) = with(|d| {
        if d.shown.get() || (d.suppressed.get() && trigger == Trigger::Hover) {
            return None;
        }
        d.shown.set(true);
        d.revealed_at.set(Some(Instant::now()));
        Some((d.dock, d.cfg.mitigations))
    })
    .flatten() else {
        return;
    };
    if mitigations {
        if let Some(c) = controller() {
            webview::resume(&c);
        }
    }
    unsafe {
        let _ = SetWindowPos(
            dock,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        if with(|d| d.cfg.force_active).unwrap_or(false) {
            // DWM draws system backdrops in their inactive (flat) look unless the frame is active.
            SendMessageW(dock, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(0)));
        }
    }
    show_hot(false);
    with(|d| {
        let token = d.token.get() + 1;
        d.token.set(token);
        let _ = d.app.emit_to("dock", "dock:revealed", token);
        log!("reveal by {trigger:?} (token {token}) {}", stats());
    });
    if trigger == Trigger::Hover {
        // Hide again if the pointer never enters the dock.
        arm_hide_timer();
    }
}

pub fn collapse() {
    let Some((dock, mitigations, suppressed)) = with(|d| {
        if !d.shown.get() {
            return None;
        }
        d.shown.set(false);
        unsafe {
            let _ = KillTimer(Some(d.hot), hotzone::TIMER_HIDE);
        }
        Some((d.dock, d.cfg.mitigations, d.suppressed.get()))
    })
    .flatten() else {
        return;
    };
    unsafe {
        let _ = ShowWindow(dock, SW_HIDE);
    }
    if mitigations {
        if let Some(c) = controller() {
            webview::suspend(&c);
        }
    }
    if !suppressed {
        show_hot(true);
    }
    log!("collapse {}", stats());
}

pub fn toggle_from_hotkey() {
    if with(|d| d.shown.get()).unwrap_or(false) {
        collapse();
    } else {
        reveal(Trigger::Hotkey);
    }
}

pub fn arm_hide_timer() {
    with(|d| unsafe { SetTimer(Some(d.hot), hotzone::TIMER_HIDE, 400, None) });
}

pub fn disarm_hide_timer() {
    with(|d| unsafe {
        let _ = KillTimer(Some(d.hot), hotzone::TIMER_HIDE);
    });
}

/// One-shot check when the hide delay elapses: keep the dock if the pointer is still on it.
pub fn on_hide_timer() {
    let Some(dock) = with(|d| d.dock) else { return };
    let over_dock = unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).is_ok() && GetAncestor(WindowFromPoint(pt), GA_ROOT) == dock
    };
    if !over_dock {
        collapse();
    }
}

pub fn set_suppressed(fullscreen: bool) {
    let changed = with(|d| {
        let changed = d.suppressed.get() != fullscreen;
        d.suppressed.set(fullscreen);
        changed
    })
    .unwrap_or(false);
    if !changed {
        return;
    }
    log!("fullscreen foreground={fullscreen} (SHQueryUserNotificationState={})", fullscreen::shell_state());
    if fullscreen {
        collapse();
        show_hot(false);
    } else if !with(|d| d.shown.get()).unwrap_or(true) {
        show_hot(true);
    }
}

/// Called once the page loaded: a dock that starts hidden can now be suspended.
pub fn on_page_ready() {
    let Some((shown, mitigations)) = with(|d| (d.shown.get(), d.cfg.mitigations)) else { return };
    log!("page ready (shown={shown})");
    if !shown && mitigations {
        if let Some(c) = controller() {
            webview::suspend(&c);
        }
    }
}

pub fn on_frame_presented(token: u32) {
    with(|d| {
        if token == d.token.get() {
            if let Some(t) = d.revealed_at.get() {
                log!("reveal {token}: first frame after {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
            }
        }
    });
}

pub fn backdrop_name() -> String {
    with(|d| format!("{:?}", d.cfg.backdrop).to_lowercase()).unwrap_or_default()
}

fn stats() -> String {
    format!(
        "[winevents={} llhook={}]",
        fullscreen::WIN_EVENTS.load(Ordering::Relaxed),
        hotzone::LL_EVENTS.load(Ordering::Relaxed)
    )
}
