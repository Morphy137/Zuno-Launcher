//! The collapsed dock: a native layered micro notch that doubles as the edge hot zone (no WebView,
//! no mouse hook, no polling). Its window procedure also hosts the dock's one-shot timers and
//! receives display / settings broadcasts, which it forwards to one handler on the UI thread.

use std::cell::RefCell;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::WindowsAndMessaging::{
            DefWindowProcW, KillTimer, MA_NOACTIVATE, SPI_SETCLIENTAREAANIMATION, SPI_SETWORKAREA, SetTimer,
            WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETTINGCHANGE,
            WM_TIMER,
        },
    },
    core::{Result, w},
};

use super::layered::{LayeredWindow, hwnd};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchEvent {
    /// The pointer reached the notch or the edge band.
    Hover,
    /// The notch was clicked.
    Click,
    /// A timer armed with [`Notch::set_timer`] elapsed (one-shot: it is already killed).
    Timer(usize),
    /// Monitors, DPI or the work area changed.
    DisplayChanged,
    /// The Windows "Animation effects" setting changed.
    AnimationSettingChanged,
    /// The Windows light/dark mode (or accent) changed.
    ColorModeChanged,
}

type Handler = Box<dyn Fn(NotchEvent)>;

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

pub struct Notch {
    window: LayeredWindow,
}

impl Notch {
    /// Creates the (hidden) notch; `handler` runs on this thread for every [`NotchEvent`].
    pub fn create(handler: impl Fn(NotchEvent) + 'static) -> Result<Self> {
        HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(handler)));
        Ok(Self { window: LayeredWindow::create(w!("ZunoDockNotch"), false, Some(wnd_proc))? })
    }

    pub fn window(&self) -> &LayeredWindow {
        &self.window
    }

    pub fn set_timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(Some(hwnd(self.window.raw())), id, ms, None) };
    }

    pub fn kill_timer(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(hwnd(self.window.raw())), id);
        }
    }
}

fn dispatch(event: NotchEvent) {
    // The handler may re-enter Win32 (show/hide windows) but never this function recursively
    // for the same message; a nested call simply finds the handler borrowed and is dropped.
    HANDLER.with(|h| {
        if let Ok(handler) = h.try_borrow()
            && let Some(handler) = handler.as_ref()
        {
            handler(event);
        }
    });
}

/// `WM_SETTINGCHANGE` names the changed area in `lParam`; `ImmersiveColorSet` is the light/dark
/// mode and accent.
unsafe fn is_color_set(lparam: LPARAM) -> bool {
    if lparam.0 == 0 {
        return false;
    }
    let area = windows::core::PCWSTR(lparam.0 as *const u16);
    unsafe { area.to_string() }.is_ok_and(|a| a == "ImmersiveColorSet")
}

unsafe extern "system" fn wnd_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    crate::ffi::guard("notch window", || LRESULT(0), || unsafe { notch_proc(window, msg, wparam, lparam) })
}

unsafe fn notch_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => dispatch(NotchEvent::Hover),
        WM_LBUTTONDOWN => dispatch(NotchEvent::Click),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER => {
            unsafe {
                let _ = KillTimer(Some(window), wparam.0);
            }
            dispatch(NotchEvent::Timer(wparam.0));
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => dispatch(NotchEvent::DisplayChanged),
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => dispatch(NotchEvent::DisplayChanged),
        WM_SETTINGCHANGE if wparam.0 == SPI_SETCLIENTAREAANIMATION.0 as usize => {
            dispatch(NotchEvent::AnimationSettingChanged)
        }
        WM_SETTINGCHANGE if unsafe { is_color_set(lparam) } => dispatch(NotchEvent::ColorModeChanged),
        _ => return unsafe { DefWindowProcW(window, msg, wparam, lparam) },
    }
    LRESULT(0)
}
