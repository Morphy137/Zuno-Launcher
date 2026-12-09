//! Win32 helpers for shell windows. Handles are raw `HWND` values (`isize`) so callers do not
//! need to share this crate's `windows` version.
//!
//! Non-activating windows (the dock) must only be shown and hidden through these functions:
//! tao's own `show()` activates the window, and it rewrites `GWL_EXSTYLE` whenever one of its
//! flags changes, dropping styles added here.

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{FILETIME, HWND, LPARAM, LRESULT, POINT, SYSTEMTIME, WPARAM},
        Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
        Graphics::Dwm::{
            DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_CLOAK, DWMWA_COLOR_NONE,
            DWMWA_NCRENDERING_POLICY, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmSetWindowAttribute,
        },
        Graphics::Gdi::{
            CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST,
            MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow, RGN_OR, SetWindowRgn,
        },
        UI::{
            Controls::SetWindowTheme,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetCaretBlinkTime, GetCursorPos, GetWindowLongPtrW,
                GetWindowPlacement, GetWindowRect, HWND_TOPMOST, IsIconic, LWA_ALPHA, MA_NOACTIVATE,
                SPI_GETCARETTIMEOUT, SPI_GETCLIENTAREAANIMATION, SW_HIDE, SW_RESTORE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
                ShowWindow, SystemParametersInfoW, WINDOWPLACEMENT, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCACTIVATE,
                WM_NCCALCSIZE, WM_NCDESTROY, WM_NCPAINT, WS_BORDER, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
                WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
                WS_SYSMENU, WS_THICKFRAME, WindowFromPoint,
            },
        },
    },
    core::{BOOL, PWSTR, w},
};

use crate::geometry::{NotchSpec, Rect};

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut _)
}

/// Windows display languages in preference order, e.g. `["es-ES", "en-US"]`.
pub fn user_ui_languages() -> Vec<String> {
    let (mut count, mut len) = (0u32, 0u32);
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut len).is_err() || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(buf.as_mut_ptr())), &mut len).is_err()
        {
            return Vec::new();
        }
        // Double-NUL-terminated list of NUL-separated names.
        buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// A Unix time as a local calendar date, in Windows' own month names: `format` is a
/// `GetDateFormatEx` picture such as `MMM d, yyyy` and `locale` a tag such as `es-ES`.
pub fn format_date(unix_seconds: u64, locale: &str, format: &str) -> Option<String> {
    /// 1601-01-01 to 1970-01-01 in 100 ns steps.
    const EPOCH: u64 = 116_444_736_000_000_000;
    let ticks = unix_seconds.checked_mul(10_000_000)?.checked_add(EPOCH)?;
    let file_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (locale, format) = (HSTRING::from(locale), HSTRING::from(format));
    let mut buffer = [0u16; 64];
    // SAFETY: every pointer refers to a live local for the duration of its call.
    let len = unsafe {
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        FileTimeToSystemTime(&file_time, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
        GetDateFormatEx(&locale, ENUM_DATE_FORMATS_FLAGS(0), Some(&local), &format, Some(&mut buffer), None)
    };
    // The length counts the terminating NUL.
    (len > 1).then(|| String::from_utf16_lossy(&buffer[..len as usize - 1]))
}

#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub rect: Rect,
    /// Effective DPI / 96.
    pub scale: f64,
}

pub fn primary_monitor() -> Monitor {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi_x, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let r = info.rcMonitor;
        Monitor {
            rect: Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
            scale: dpi_x as f64 / 96.0,
        }
    }
}

/// Outer bounds of a window in physical px.
pub fn window_rect(raw: isize) -> Option<Rect> {
    let mut r = Default::default();
    unsafe { GetWindowRect(hwnd(raw), &mut r) }.ok().map(|_| Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

/// Outer bounds (physical px, screen coordinates) a window has when not maximized or minimized.
pub fn restore_rect(raw: isize) -> Option<Rect> {
    unsafe {
        let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(hwnd(raw), &mut placement).ok()?;
        // The restore position is in work-area coordinates: shift it by the work area's offset.
        let monitor = MonitorFromWindow(hwnd(raw), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (dx, dy) = (info.rcWork.left - info.rcMonitor.left, info.rcWork.top - info.rcMonitor.top);
        let r = placement.rcNormalPosition;
        Some(Rect { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy })
    }
}

/// Moves and sizes a window (outer bounds, physical px) without touching z-order or focus.
pub fn move_window(raw: isize, r: Rect) {
    unsafe {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let _ = SetWindowPos(hwnd(raw), None, r.left, r.top, r.width(), r.height(), flags);
    }
}

/// Work area (monitor minus the taskbar) of the monitor a window is on, physical px.
pub fn work_area(raw: isize) -> Rect {
    unsafe {
        let monitor = MonitorFromWindow(hwnd(raw), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let r = info.rcWork;
        Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

/// Whole-window opacity (backdrop included) for open / close motion. `None` drops the layered
/// style again so the window renders normally at rest.
pub fn set_window_alpha(raw: isize, alpha: Option<u8>) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE) as u32;
        match alpha {
            Some(a) => {
                if ex & WS_EX_LAYERED.0 == 0 {
                    SetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE, (ex | WS_EX_LAYERED.0) as isize);
                }
                let _ = SetLayeredWindowAttributes(hwnd(raw), Default::default(), a, LWA_ALPHA);
            }
            None if ex & WS_EX_LAYERED.0 != 0 => {
                SetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE, (ex & !WS_EX_LAYERED.0) as isize);
            }
            None => {}
        }
    }
}

const DOCK_SUBCLASS_ID: usize = 0x5A55_4E4F;
// Undocumented uxtheme non-client frame/caption draw messages sent when DWM NC rendering is off.
const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
const WM_NCUAHDRAWFRAME: u32 = 0x00AF;

// Swallows non-client paint/activation/erase messages so uxtheme/DefWindowProcW never draws a
// classic Aero Basic caption onto the dock HWND's GDI redirection bitmap behind SetWindowRgn.
unsafe extern "system" fn dock_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => LRESULT(0),
        WM_NCACTIVATE => LRESULT(1),
        WM_ERASEBKGND => LRESULT(1),
        WM_NCCALCSIZE => LRESULT(0),
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(dock_subclass_proc), uid_subclass);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        },
        _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
    }
}

/// Prepares the dock WebView window as a bare `WS_POPUP` tool window without caption, frame, or
/// uxtheme/DWM non-client rendering, preventing Windows from painting a classic non-client caption
/// behind the concave shoulders when `SetWindowRgn` is set.
pub fn prepare_dock_window(raw: isize) {
    let target = hwnd(raw);
    unsafe {
        let style = GetWindowLongPtrW(target, GWL_STYLE) as u32;
        let strip =
            (WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0;
        let popup = (style & !strip) | (WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS).0;
        SetWindowLongPtrW(target, GWL_STYLE, popup as isize);
    }
    make_shell_tool_window(raw);
    unsafe {
        let ex = GetWindowLongPtrW(target, GWL_EXSTYLE) as u32;
        let strip_ex = (WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME).0;
        SetWindowLongPtrW(target, GWL_EXSTYLE, (ex & !strip_ex) as isize);
        let _ = SetWindowTheme(target, w!(""), w!(""));
    }
    hide_accent_border(raw);
    unsafe {
        let nc_policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            target,
            DWMWA_NCRENDERING_POLICY,
            (&raw const nc_policy).cast(),
            size_of_val(&nc_policy) as u32,
        );
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            target,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            size_of::<u32>() as u32,
        );
        let no_transitions = BOOL(1);
        let _ = DwmSetWindowAttribute(
            target,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const no_transitions).cast(),
            size_of::<BOOL>() as u32,
        );
        let _ = SetWindowSubclass(target, Some(dock_subclass_proc), DOCK_SUBCLASS_ID, 0);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(target, None, 0, 0, 0, 0, flags);
    }
}

/// Topmost, non-activating, hidden from Alt+Tab and the taskbar.
pub fn make_shell_tool_window(raw: isize) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE) as u32;
        let ex = (ex | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST).0) & !WS_EX_APPWINDOW.0;
        SetWindowLongPtrW(hwnd(raw), GWL_EXSTYLE, ex as isize);
    }
}

/// Drops the 1 px DWM edge that Windows tints with the accent color when "Show accent color on
/// title bars and window borders" is on. Undecorated tao windows keep `WS_CAPTION`, so the top
/// row is caption, not border: both colors are cleared.
pub fn hide_accent_border(raw: isize) {
    unsafe {
        let none = DWMWA_COLOR_NONE;
        for attribute in [DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR] {
            let _ = DwmSetWindowAttribute(hwnd(raw), attribute, (&raw const none).cast(), size_of::<u32>() as u32);
        }
    }
}

/// Windows 11 rounded window corners (`round`), or square ones.
pub fn set_rounded_corners(raw: isize, round: bool) {
    let preference = if round { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd(raw),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const preference).cast(),
            size_of_val(&preference) as u32,
        );
    }
}

/// Cloaks (or uncloaks) a window: DWM composes nothing of it while its page keeps rendering, so
/// it can be shown and painted before anything of it is seen.
pub fn set_cloaked(raw: isize, cloaked: bool) {
    let value = i32::from(cloaked);
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd(raw), DWMWA_CLOAK, (&raw const value).cast(), size_of_val(&value) as u32);
    }
}

pub fn set_topmost_bounds(raw: isize, r: Rect) {
    unsafe {
        let _ = SetWindowPos(hwnd(raw), Some(HWND_TOPMOST), r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE);
    }
}

/// Shows a topmost window without taking focus from the foreground app.
pub fn show_no_activate(raw: isize) {
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(hwnd(raw), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    }
}

pub fn is_minimized(raw: isize) -> bool {
    unsafe { IsIconic(hwnd(raw)).as_bool() }
}

/// Restores a minimized window (and shows it).
pub fn restore(raw: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(raw), SW_RESTORE);
    }
}

pub fn hide(raw: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(raw), SW_HIDE);
    }
}

/// Clips hit-testing (and painting) to `spec` dilated by `margin`, offset by `offset_x` physical px,
/// plus an optional extra rectangle. Outside the region clicks reach the window underneath.
pub fn apply_notch_region(raw: isize, spec: &NotchSpec, offset_x: i32, scale: f64, margin: f64, extra: Option<Rect>) {
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        let add = |left: i32, top: i32, right: i32, bottom: i32| {
            let part = CreateRectRgn(left, top, right, bottom);
            CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        };
        for (row, x0, x1) in spec.region_spans(scale, margin) {
            add(offset_x + x0, row, offset_x + x1, row + 1);
        }
        if let Some(r) = extra {
            add(r.left, r.top, r.right, r.bottom);
        }
        // The system owns the region after a successful call. Pass `false` for `bRedraw` so
        // region updates never trigger synchronous GDI non-client painting over WebView2.
        if SetWindowRgn(hwnd(raw), Some(region), false) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}

/// Clips the window to nothing: it stays shown (its webview keeps rendering) but draws nothing
/// and lets every click through.
pub fn clear_region(raw: isize) {
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        if SetWindowRgn(hwnd(raw), Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt).ok().map(|_| (pt.x, pt.y)) }
}

/// True when the cursor is over `raw` (or one of its children), honouring window regions.
pub fn cursor_over(raw: isize) -> bool {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).is_ok() && GetAncestor(WindowFromPoint(pt), GA_ROOT) == hwnd(raw)
    }
}

/// The Windows "Animation effects" setting (Settings > Accessibility > Visual effects).
pub fn animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled.as_bool()
}

/// The text caret's blink interval in ms (`None`: it does not blink) and the idle time in ms after
/// which it stops blinking (Settings › Accessibility › Text cursor; Windows' default is 5000).
pub fn caret_blink() -> (Option<u32>, u32) {
    let interval = unsafe { GetCaretBlinkTime() };
    let mut timeout: u32 = 5000;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCARETTIMEOUT,
            0,
            Some(&mut timeout as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    ((interval != 0 && interval != u32::MAX).then_some(interval), timeout)
}

/// Windows light/dark mode: `apps` is the app mode (windows), otherwise the system mode (taskbar,
/// Start). True when dark. Missing values mean light, as on a fresh Windows install.
pub fn uses_dark_mode(apps: bool) -> bool {
    use windows::{
        Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        core::w,
    };
    let value = if apps { w!("AppsUseLightTheme") } else { w!("SystemUsesLightTheme") };
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && light == 0
}

/// DWM dark mode for a window's frame and backdrop (Mica tints dark with it).
pub fn set_dark_frame(raw: isize, dark: bool) {
    use windows::Win32::Graphics::Dwm::DWMWA_USE_IMMERSIVE_DARK_MODE;
    let value = BOOL::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd(raw),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const value).cast(),
            size_of::<BOOL>() as u32,
        );
    }
}

/// Thickness of the Windows taskbar in physical px (its height when it sits at the bottom), or
/// `None` when it cannot be read.
pub fn taskbar_thickness() -> Option<i32> {
    use windows::Win32::UI::Shell::{ABM_GETTASKBARPOS, APPBARDATA, SHAppBarMessage};
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } == 0 {
        return None;
    }
    let r = data.rc;
    let thickness = (r.right - r.left).min(r.bottom - r.top);
    (thickness > 0).then_some(thickness)
}

/// Paints the 1 px DWM caption row of an undecorated window in `rgb`, so the top edge continues
/// the page's own surface instead of showing the accent or a backdrop-tinted line.
pub fn set_caption_color(raw: isize, [r, g, b]: [u8; 3]) {
    use windows::Win32::Graphics::Dwm::DWMWA_CAPTION_COLOR;
    let color = u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16);
    unsafe {
        let _ =
            DwmSetWindowAttribute(hwnd(raw), DWMWA_CAPTION_COLOR, (&raw const color).cast(), size_of::<u32>() as u32);
    }
}
