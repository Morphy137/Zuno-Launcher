//! Out-of-context WinEvent hooks, delivered on the installing (UI) thread.
//!
//! - Always on: `EVENT_SYSTEM_FOREGROUND`, plus `EVENT_OBJECT_LOCATIONCHANGE` scoped to the
//!   foreground window's process only (apps that go fullscreen without a focus change, S2).
//! - Only while a surface shows running state (the dock, the hub's Running sets): top-level window
//!   show / hide / destroy / cloak changes, so running indicators stay current without any
//!   polling and cost nothing while everything is hidden.

use std::cell::{Cell, RefCell};

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow},
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            CHILDID_SELF, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, GA_ROOT, GWL_STYLE, GetAncestor,
            GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
            IsWindowVisible, IsZoomed, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_THICKFRAME,
        },
    },
};

use super::layered::hwnd;
use crate::geometry::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinEvent {
    Foreground(isize),
    /// The foreground window moved or resized.
    ForegroundMoved(isize),
    /// The foreground window was hidden or destroyed; focus may now be nowhere, which Windows
    /// does not report as a foreground change.
    ForegroundGone,
    /// A top-level window appeared, disappeared or was (un)cloaked.
    WindowsChanged,
}

type Handler = Box<dyn Fn(WinEvent)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
    static FOREGROUND: Cell<isize> = const { Cell::new(0) };
    /// Hooks scoped to the foreground process: (pid, location hook, destroy/hide hook).
    static PROCESS_HOOKS: Cell<(u32, isize, isize)> = const { Cell::new((0, 0, 0)) };
    static WINDOW_HOOKS: Cell<[isize; 2]> = const { Cell::new([0, 0]) };
    static WATCHERS: Cell<u8> = const { Cell::new(0) };
    static FOREGROUND_HOOK: Cell<isize> = const { Cell::new(0) };
}

/// Who needs window change events: the hooks stay installed while any of them does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watcher {
    Dock = 1,
    Hub = 2,
    /// A Running sets widget on the desktop.
    Widgets = 4,
}

/// Installs the foreground hooks; `handler` runs on this thread. Installing again only swaps the
/// handler: a second hook would deliver every event twice.
pub fn install(handler: impl Fn(WinEvent) + 'static) {
    HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(handler)));
    if FOREGROUND_HOOK.get() != 0 {
        return;
    }
    unsafe {
        // Own windows included: focus moving from a fullscreen app to Zuno must lift the hide.
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        FOREGROUND_HOOK.set(hook.0 as isize);
        track_foreground(GetForegroundWindow());
    }
}

/// The current foreground window, asked from the system (the hook can lag behind minimize and
/// restore transitions).
pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Registers or drops `watcher`; the top-level window change hooks exist while anyone watches.
pub fn watch_windows(watcher: Watcher, on: bool) {
    let watchers = if on { WATCHERS.get() | watcher as u8 } else { WATCHERS.get() & !(watcher as u8) };
    WATCHERS.set(watchers);
    let on = watchers != 0;
    let hooks = WINDOW_HOOKS.get();
    if on == (hooks[0] != 0) {
        return;
    }
    unsafe {
        if on {
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            let a = SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, None, Some(on_event), 0, 0, flags);
            let b = SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(on_event), 0, 0, flags);
            WINDOW_HOOKS.set([a.0 as isize, b.0 as isize]);
        } else {
            for h in hooks.into_iter().filter(|&h| h != 0) {
                let _ = UnhookWinEvent(HWINEVENTHOOK(h as *mut _));
            }
            WINDOW_HOOKS.set([0, 0]);
        }
    }
}

fn watching_windows() -> bool {
    WATCHERS.get() != 0
}

fn emit(event: WinEvent) {
    HANDLER.with(|h| {
        if let Ok(handler) = h.try_borrow()
            && let Some(handler) = handler.as_ref()
        {
            handler(event);
        }
    });
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    crate::ffi::guard("window event", || (), || dispatch_event(event, window, id_object, id_child));
}

fn dispatch_event(event: u32, window: HWND, id_object: i32, id_child: i32) {
    let is_window = id_object == OBJID_WINDOW.0 && id_child == CHILDID_SELF as i32;
    match event {
        EVENT_SYSTEM_FOREGROUND => {
            unsafe { track_foreground(window) };
            emit(WinEvent::Foreground(window.0 as isize));
        }
        EVENT_OBJECT_LOCATIONCHANGE if is_window && window.0 as isize == FOREGROUND.get() => {
            emit(WinEvent::ForegroundMoved(window.0 as isize))
        }
        EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE if is_window && window.0 as isize == FOREGROUND.get() => {
            FOREGROUND.set(0);
            emit(WinEvent::ForegroundGone);
            if watching_windows() {
                emit(WinEvent::WindowsChanged);
            }
        }
        EVENT_OBJECT_DESTROY
        | EVENT_OBJECT_SHOW
        | EVENT_OBJECT_HIDE
        | EVENT_OBJECT_CLOAKED
        | EVENT_OBJECT_UNCLOAKED
            // The foreground process hook's DESTROY..HIDE range also reports SHOW (tooltips,
            // menus): rescan only while someone shows running state.
            if is_window && !window.is_invalid() && watching_windows() =>
        {
            // Destroyed windows have no ancestor any more; anything else must be top-level.
            let top_level = event == EVENT_OBJECT_DESTROY || unsafe { GetAncestor(window, GA_ROOT) } == window;
            if top_level {
                emit(WinEvent::WindowsChanged);
            }
        }
        _ => {}
    }
}

/// Re-scopes the per-process hooks to the new foreground window's process.
unsafe fn track_foreground(window: HWND) {
    FOREGROUND.set(window.0 as isize);
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    let (old_pid, old_location, old_gone) = PROCESS_HOOKS.get();
    if pid == old_pid {
        return;
    }
    unsafe {
        for hook in [old_location, old_gone].into_iter().filter(|&h| h != 0) {
            let _ = UnhookWinEvent(HWINEVENTHOOK(hook as *mut _));
        }
        let hook =
            |first, last| SetWinEventHook(first, last, None, Some(on_event), pid, 0, WINEVENT_OUTOFCONTEXT).0 as isize;
        let hooks = if pid == 0 || pid == std::process::id() {
            (pid, 0, 0)
        } else {
            (
                pid,
                hook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
                hook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            )
        };
        PROCESS_HOOKS.set(hooks);
    }
}

/// True when `window` is a fullscreen app covering the whole `monitor` it is on (DWM frame
/// bounds). Never the desktop or the taskbar, never a cloaked window (DWM keeps some shell
/// windows, such as the monitor-sized "Windows Input Experience", visible but cloaked), and never
/// a maximized resizable window, which covers the monitor when the taskbar auto-hides.
pub fn covers_monitor(window: isize, monitor: Rect) -> bool {
    let window = hwnd(window);
    unsafe {
        if window.is_invalid() || !IsWindowVisible(window).as_bool() {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        let mut cloaked = 0u32;
        let cloaked_read =
            DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, size_of::<u32>() as u32);
        if cloaked_read.is_ok() && cloaked != 0 {
            return false;
        }
        let resizable = GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        if IsZoomed(window).as_bool() && resizable {
            return false;
        }
        let on = MonitorFromWindow(window, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if on.is_invalid() || !GetMonitorInfoW(on, &mut info).as_bool() {
            return false;
        }
        let m = info.rcMonitor;
        if (m.left, m.top, m.right, m.bottom) != (monitor.left, monitor.top, monitor.right, monitor.bottom) {
            return false;
        }
        let mut r = RECT::default();
        let frame = DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut _ as *mut _,
            size_of::<RECT>() as u32,
        );
        if frame.is_err() && GetWindowRect(window, &mut r).is_err() {
            return false;
        }
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn window_changes_are_dropped_while_nobody_watches() {
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        HANDLER.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |e| {
                if e == WinEvent::WindowsChanged {
                    seen.set(seen.get() + 1);
                }
            }))
        });
        let fire = || unsafe {
            on_event(HWINEVENTHOOK::default(), EVENT_OBJECT_DESTROY, HWND(0x1234 as *mut _), OBJID_WINDOW.0, 0, 0, 0)
        };
        fire();
        assert_eq!(count.get(), 0);
        WATCHERS.set(Watcher::Dock as u8);
        fire();
        assert_eq!(count.get(), 1);
        WATCHERS.set(0);
    }
}
