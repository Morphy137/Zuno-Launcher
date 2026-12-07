//! Event-driven fullscreen detection.
//!
//! EVENT_SYSTEM_FOREGROUND catches app switches. Apps that go fullscreen without changing the
//! foreground window (F11, video players) are caught by EVENT_OBJECT_LOCATIONCHANGE, hooked only
//! for the foreground window's process so unrelated windows never wake us up.

use std::{
    cell::Cell,
    sync::atomic::{AtomicU64, Ordering},
};

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONULL},
    },
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        Shell::SHQueryUserNotificationState,
        WindowsAndMessaging::{
            GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
            IsWindowVisible, CHILDID_SELF, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND,
            OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        },
    },
};

use crate::dock;

pub static WIN_EVENTS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static FOREGROUND: Cell<HWND> = Cell::new(HWND::default());
    static LOCATION_HOOK: Cell<(u32, HWINEVENTHOOK)> = Cell::new((0, HWINEVENTHOOK::default()));
}

pub fn install() {
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        on_foreground(GetForegroundWindow());
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    WIN_EVENTS.fetch_add(1, Ordering::Relaxed);
    if event == EVENT_SYSTEM_FOREGROUND {
        on_foreground(hwnd);
    } else if event == EVENT_OBJECT_LOCATIONCHANGE
        && hwnd == FOREGROUND.get()
        && id_object == OBJID_WINDOW.0
        && id_child == CHILDID_SELF as i32
    {
        dock::set_suppressed(is_fullscreen(hwnd));
    }
}

unsafe fn on_foreground(hwnd: HWND) {
    FOREGROUND.set(hwnd);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let (old_pid, old_hook) = LOCATION_HOOK.get();
    if pid != old_pid {
        if !old_hook.is_invalid() {
            let _ = UnhookWinEvent(old_hook);
        }
        let hook = if pid == 0 || pid == std::process::id() {
            HWINEVENTHOOK::default()
        } else {
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(on_event),
                pid,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        LOCATION_HOOK.set((pid, hook));
    }
    dock::set_suppressed(is_fullscreen(hwnd));
}

/// Shell's own notion of "busy" (fullscreen D3D, presentation mode, ...), logged for comparison.
pub fn shell_state() -> String {
    unsafe { SHQueryUserNotificationState().map(|s| format!("{}", s.0)).unwrap_or_else(|e| format!("{e:?}")) }
}

unsafe fn is_fullscreen(hwnd: HWND) -> bool {
    if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() {
        return false;
    }
    let mut class = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut class) as usize;
    let class = String::from_utf16_lossy(&class[..len]);
    if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return false;
    }
    // Only the dock's monitor matters.
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
    let Some(target) = dock::monitor_rect(monitor) else {
        return false;
    };
    let mut rect = RECT::default();
    let frame = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut rect as *mut _ as *mut _,
        size_of::<RECT>() as u32,
    );
    if frame.is_err() && GetWindowRect(hwnd, &mut rect).is_err() {
        return false;
    }
    rect.left <= target.left && rect.top <= target.top && rect.right >= target.right && rect.bottom >= target.bottom
}
