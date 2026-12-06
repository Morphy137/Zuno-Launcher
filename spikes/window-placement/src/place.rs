//! Moving a window so its *visible* frame matches a target rect on a monitor.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, IsZoomed, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
    SWP_NOZORDER, SW_RESTORE, SW_SHOWMAXIMIZED,
};

use crate::win::{self, Rect};

/// Places `hwnd` so DWMWA_EXTENDED_FRAME_BOUNDS == `target`, then maximizes if asked.
/// Returns the number of SetWindowPos passes used.
pub fn place(hwnd: HWND, target: Rect, maximized: bool) -> windows::core::Result<u32> {
    unsafe {
        if IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
    }
    let mut passes = 0;
    // Invisible borders scale with the window's DPI, so crossing to a monitor with another DPI
    // (WM_DPICHANGED) changes them: re-measure and correct until the frame matches.
    for _ in 0..3 {
        passes += 1;
        let wr = win::window_rect(hwnd);
        let fb = win::frame_bounds(hwnd);
        let (bl, bt) = (fb.x - wr.x, fb.y - wr.y);
        let (br, bb) = ((wr.x + wr.w) - (fb.x + fb.w), (wr.y + wr.h) - (fb.y + fb.h));
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                target.x - bl,
                target.y - bt,
                target.w + bl + br,
                target.h + bt + bb,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )?;
        }
        if win::frame_bounds(hwnd).max_delta(&target) <= 1 {
            break;
        }
    }
    if maximized {
        // Maximize happens on the monitor the window currently sits on, and the restore
        // rect stays at `target`, so un-maximizing lands where the layout expects.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
        }
    }
    Ok(passes)
}

/// Is the window where the layout wants it?
pub fn is_placed(hwnd: HWND, target: Rect, maximized: bool, monitor_handle: isize) -> bool {
    if maximized {
        let on_monitor = win::monitor_handle(hwnd) == monitor_handle;
        return on_monitor && win::show_state(hwnd) == "maximized";
    }
    win::show_state(hwnd) == "normal" && win::frame_bounds(hwnd).max_delta(&target) <= 2
}
