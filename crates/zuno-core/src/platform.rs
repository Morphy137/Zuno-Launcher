//! Win32 helpers for shell windows. Handles are raw `HWND` values (`isize`) so callers do not
//! need to share this crate's `windows` version.

use windows::{
    Win32::{
        Foundation::{FILETIME, HWND, POINT, SYSTEMTIME},
        Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
        Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmSetWindowAttribute,
        },
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
            MonitorFromWindow,
        },
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{
                GetCaretBlinkTime, GetCursorPos, GetWindowPlacement, GetWindowRect, IsIconic, IsZoomed,
                SPI_GETCARETTIMEOUT, SPI_GETCLIENTAREAANIMATION, SW_HIDE, SW_RESTORE, SWP_NOACTIVATE,
                SWP_NOOWNERZORDER, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowPos, ShowWindow,
                SystemParametersInfoW, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
            },
        },
    },
    core::HSTRING,
    core::{BOOL, PWSTR},
};

use crate::geometry::Rect;

/// The folder the installer put Zuno in (`installer/zuno.nsi`).
pub fn installed_dir() -> Option<std::path::PathBuf> {
    crate::autostart::read_string(windows::core::w!(r"Software\Zuno\Zuno"), windows::core::w!(""))
        .filter(|dir| !dir.is_empty())
        .map(Into::into)
}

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

pub fn is_minimized(raw: isize) -> bool {
    unsafe { IsIconic(hwnd(raw)).as_bool() }
}

/// The window is maximized, or minimized from maximized (it comes back maximized).
pub fn restores_maximized(raw: isize) -> bool {
    unsafe {
        if IsZoomed(hwnd(raw)).as_bool() {
            return true;
        }
        let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        IsIconic(hwnd(raw)).as_bool()
            && GetWindowPlacement(hwnd(raw), &mut placement).is_ok()
            && placement.flags.contains(WPF_RESTORETOMAXIMIZED)
    }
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

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt).ok().map(|_| (pt.x, pt.y)) }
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
