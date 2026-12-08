//! Win32 glue the spike needs on top of GPUI: raw HWND access, window styles, regions,
//! show/hide, desktop pinning, a global hotkey thread and timing.

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{FILETIME, HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{CreatePolygonRgn, SetWindowRgn, WINDING},
        System::Threading::{GetCurrentProcess, GetProcessTimes},
        UI::{
            Input::KeyboardAndMouse::{
                HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey,
            },
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

pub fn hwnd(window: &Window) -> HWND {
    match HasWindowHandle::window_handle(window).expect("window handle").as_raw() {
        RawWindowHandle::Win32(handle) => HWND(handle.hwnd.get() as *mut _),
        _ => unreachable!("Windows only"),
    }
}

/// Tool window (no taskbar, no Alt+Tab) that never takes activation.
pub fn make_tool_noactivate(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let ex = (ex & !WS_EX_APPWINDOW.0) | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
        // GPUI answers WM_MOUSEACTIVATE with MA_ACTIVATE; override it.
        let _ = SetWindowSubclass(hwnd, Some(noactivate_proc), 1, 0);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

unsafe extern "system" fn noactivate_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    // data == 1: desktop widget, keep it at the bottom of the z-order.
    if data == 1 && msg == WM_WINDOWPOSCHANGING {
        let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
        pos.hwndInsertAfter = HWND_BOTTOM;
        pos.flags &= !SWP_NOZORDER;
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Turns off DWM's frame shadow, border and rounded corners for frameless overlays.
pub fn disable_dwm_frame(hwnd: HWND) {
    use windows::Win32::Graphics::Dwm::*;
    unsafe {
        let policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_NCRENDERING_POLICY, &policy as *const _ as _, 4);
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
    }
}

/// Paint-only overlay: layered + transparent, so every click falls through it.
pub fn make_click_through(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let ex = ex | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
        let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
    }
    disable_dwm_frame(hwnd);
}

/// Experiment: WS_EX_TRANSPARENT without WS_EX_LAYERED.
pub fn make_click_through_no_layered(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let ex = ex | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
    }
}

/// Desktop widget: bottom of the z-order, owned by the desktop shell window so that
/// "Show desktop" (Win+D) does not minimize it.
pub fn pin_to_desktop(hwnd: HWND, owner_progman: bool) {
    unsafe {
        make_tool_noactivate(hwnd);
        disable_dwm_frame(hwnd);
        let _ = SetWindowSubclass(hwnd, Some(noactivate_proc), 2, 1);
        if owner_progman {
            if let Ok(progman) = FindWindowW(w!("Progman"), None) {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman.0 as isize);
            }
        }
        let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// GPUI places a PopUp's client area 4 px above the requested origin (its border offset
/// assumes a top frame the window does not have): move the window so the client origin lands
/// on `(x, y)` physical px.
pub fn align_client(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let mut rect = windows::Win32::Foundation::RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let mut origin = POINT::default();
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        let (dx, dy) = (x - origin.x, y - origin.y);
        if dx != 0 || dy != 0 {
            let _ = SetWindowPos(hwnd, None, rect.left + dx, rect.top + dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// Hit-test region from a polygon in physical client pixels. Regions use window coordinates
/// and GPUI windows keep an invisible resize border, so the client offset is added.
pub fn set_region(hwnd: HWND, points: &[(i32, i32)]) {
    let (dx, dy) = unsafe {
        let mut rect = windows::Win32::Foundation::RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let mut origin = POINT::default();
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        let mut client = windows::Win32::Foundation::RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        if std::env::var_os("SPIKE_DEBUG").is_some() {
            log(&format!("region window=({},{})-({},{}) client={}x{} at ({},{})", rect.left, rect.top, rect.right, rect.bottom, client.right, client.bottom, origin.x, origin.y));
        }
        (origin.x - rect.left, origin.y - rect.top)
    };
    let pts: Vec<POINT> = points.iter().map(|&(x, y)| POINT { x: x + dx, y: y + dy }).collect();
    unsafe {
        let rgn = CreatePolygonRgn(&pts, WINDING);
        // The system owns the region afterwards; bRedraw false like the Tauri dock.
        SetWindowRgn(hwnd, Some(rgn), false);
    }
}

pub fn show_activate(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

pub fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() }
}

#[derive(Clone, Copy, Debug)]
pub enum Hotkey {
    Dock,
    Hub,
    Quit,
}

/// Registers Ctrl+Alt+G (dock), Ctrl+Alt+H (hub) and Ctrl+Alt+Q (quit) on a dedicated
/// message thread and forwards presses with their arrival time.
pub fn spawn_hotkeys(tx: async_channel::Sender<(Hotkey, Instant)>) {
    std::thread::spawn(move || unsafe {
        let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
        for (id, vk) in [(1, 'G'), (2, 'H'), (3, 'Q')] {
            if RegisterHotKey(None, id, mods, vk as u32).is_err() {
                log(&format!("hotkey Ctrl+Alt+{vk} unavailable"));
            }
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                let key = match msg.wParam.0 {
                    1 => Hotkey::Dock,
                    2 => Hotkey::Hub,
                    _ => Hotkey::Quit,
                };
                if tx.send_blocking((key, Instant::now())).is_err() {
                    break;
                }
            }
        }
    });
}

/// Milliseconds since the OS created this process (cold-start reference).
pub fn since_process_start() -> Duration {
    static START: OnceLock<u64> = OnceLock::new();
    let start = *START.get_or_init(|| unsafe {
        let (mut c, mut e, mut k, mut u) = Default::default();
        let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u);
        filetime(c)
    });
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime() };
    Duration::from_micros(filetime(now).saturating_sub(start) / 10)
}

fn filetime(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

/// Appends to `%TEMP%\zuno-gpui-spike.log` (read by `scripts/measure.ps1`) and stderr.
pub fn log(line: &str) {
    use std::io::Write;
    eprintln!("{line}");
    let path = std::env::temp_dir().join("zuno-gpui-spike.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}
