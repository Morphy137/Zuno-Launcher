//! Raw Win32 operations on GPUI windows. Everything GPUI's Windows backend does not offer (tool
//! windows, activation, z-order, desktop ownership, regions, DWM frame) lives here, so a GPUI
//! update that changes one of these quirks is fixed in one place.

use std::{cell::RefCell, collections::HashMap};

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DWMWA_TRANSITIONS_FORCEDISABLED,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
            },
            Gdi::{ClientToScreen, RDW_INVALIDATE, RedrawWindow, ValidateRect},
        },
        UI::{
            Controls::MARGINS,
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, w},
};

use crate::{dpi, region::Region};

pub(crate) fn hwnd_of(window: &Window) -> HWND {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => HWND(handle.hwnd.get() as *mut _),
        _ => unreachable!("zuno-shell only runs on Windows"),
    }
}

pub(crate) fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut _)
}

/// Per-window behavior the subclass enforces. Lives on the UI thread, keyed by HWND.
#[derive(Default)]
pub(crate) struct Behavior {
    /// Answer `WM_MOUSEACTIVATE` with `MA_NOACTIVATE` (GPUI answers `MA_ACTIVATE`).
    pub no_activate: bool,
    /// Keep the window at the bottom of the z-order (desktop widgets).
    pub bottom: bool,
    /// Last region, re-applied at the new DPI when the window changes monitors or scale.
    pub region: Option<Region>,
    /// Smallest client size the user can resize to, logical px; changeable at run time (GPUI's
    /// own minimum is fixed when the window opens).
    pub min_size: Option<(f32, f32)>,
    /// The client area is the whole window, with no non-client frame (see [`make_app_frame`]).
    pub frameless: bool,
    /// Moving as the image it last drew (see [`freeze`]).
    pub frozen: Option<Frozen>,
}

#[derive(Clone, Copy)]
pub(crate) struct Frozen {
    /// DPI GPUI drew at when the window froze.
    dpi: u32,
    /// Latest DPI Windows reported while frozen, applied on thaw.
    pending_dpi: Option<u32>,
}

thread_local! {
    static BEHAVIORS: RefCell<HashMap<isize, Behavior>> = RefCell::new(HashMap::new());
}

const SUBCLASS_ID: usize = 0x5A55;

/// Installs the shell subclass once and lets `f` change the window's behavior.
pub(crate) fn with_behavior<R>(hwnd: HWND, f: impl FnOnce(&mut Behavior) -> R) -> R {
    let (result, install) = BEHAVIORS.with(|map| {
        let mut map = map.borrow_mut();
        let install = !map.contains_key(&(hwnd.0 as isize));
        (f(map.entry(hwnd.0 as isize).or_default()), install)
    });
    if install {
        unsafe {
            let _ = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0);
        }
    }
    result
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    // GPUI's own window procedure runs inside DefSubclassProc and has its own boundary; this
    // keeps a panic in Zuno's handling from aborting.
    zuno_core::ffi::guard(
        "window subclass",
        || unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
        || unsafe { subclass(hwnd, msg, wparam, lparam, id) },
    )
}

unsafe fn subclass(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, id: usize) -> LRESULT {
    let key = hwnd.0 as isize;
    let flags = BEHAVIORS.with(|map| map.borrow().get(&key).map(|b| (b.no_activate, b.bottom, b.frozen.is_some())));
    let (no_activate, bottom, frozen) = flags.unwrap_or_default();
    match msg {
        // GPUI never hears of a frozen window's moves (a move would relayout and redraw it)
        // and draws nothing in it; the DPI change waits for the thaw.
        WM_MOVE if frozen => return LRESULT(0),
        WM_PAINT if frozen => unsafe {
            let _ = ValidateRect(Some(hwnd), None);
            return LRESULT(0);
        },
        WM_DPICHANGED if frozen => {
            let dpi = u32::from(wparam.0 as u16);
            with_behavior(hwnd, |b| {
                if let Some(f) = b.frozen.as_mut() {
                    f.pending_dpi = Some(dpi);
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEACTIVATE if no_activate => return LRESULT(MA_NOACTIVATE as isize),
        // Passive surfaces (dock, widgets) have no taskbar button to come back from: "minimize
        // all" (Win+M, Win+D on some builds) must not leave them as minimized bars.
        WM_SYSCOMMAND if no_activate && (wparam.0 & 0xFFF0) == SC_MINIMIZE as usize => return LRESULT(0),
        WM_SIZE if no_activate && wparam.0 == SIZE_MINIMIZED as usize => unsafe {
            let _ = ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
        },
        WM_WINDOWPOSCHANGING if bottom => {
            let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            if redirects_to_bottom(pos.flags) {
                pos.hwndInsertAfter = HWND_BOTTOM;
            }
        }
        WM_DPICHANGED => {
            // GPUI moves and resizes the window first; the region follows at the new scale.
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            let region = BEHAVIORS.with(|map| map.borrow().get(&key).and_then(|b| b.region.clone()));
            if let Some(region) = region {
                apply_region(hwnd, &region);
            }
            return result;
        }
        WM_GETMINMAXINFO => {
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            let min = BEHAVIORS.with(|map| map.borrow().get(&key).and_then(|b| b.min_size));
            if let Some((width, height)) = min {
                let s = scale(hwnd);
                let (dx, dy) = client_offset(hwnd);
                let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize.x = dpi::to_physical(width, s) + 2 * dx;
                info.ptMinTrackSize.y = dpi::to_physical(height, s) + dy + dx;
            }
            return result;
        }
        WM_NCCALCSIZE if wparam.0 != 0 && is_frameless(key) => {
            let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
            let outer = params.rgrc[0];
            let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            // Maximized, the frame is off screen and GPUI's own calculation stands.
            if !unsafe { IsZoomed(hwnd) }.as_bool() {
                params.rgrc[0] = outer;
            }
            return result;
        }
        // With no frame outside the visible window, the resize border is inside it.
        WM_NCHITTEST if is_frameless(key) && !unsafe { IsZoomed(hwnd) }.as_bool() => {
            let mut window = RECT::default();
            let _ = unsafe { GetWindowRect(hwnd, &mut window) };
            let point = POINT { x: i32::from(lparam.0 as i16), y: i32::from((lparam.0 >> 16) as i16) };
            if let Some(code) = resize_hit(window, point, dpi::to_physical(RESIZE_BORDER, scale(hwnd))) {
                return LRESULT(code as isize);
            }
        }
        WM_NCDESTROY => {
            BEHAVIORS.with(|map| map.borrow_mut().remove(&key));
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), id);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Width of the resize border of a frameless window, logical px: whatever is grabbed there
/// resizes, so controls along the left, right and bottom edges keep clear of it.
pub const RESIZE_BORDER: f32 = 6.0;

/// The hub: an ordinary app window drawn edge to edge.
///
/// `WS_CAPTION` is what Windows checks for its own window motions: without it the window has no
/// open, minimize or restore animation, and a click on its taskbar button cannot minimize it. The
/// caption itself never shows, since `WM_NCCALCSIZE` makes the client area the whole window.
///
/// Windows 11 paints the backdrop on a 1 px strip outside the left, right and bottom of the client
/// area, which reads as an outline once the border color is off. Making the client area the whole
/// window (as GPUI already does for the top) removes it; DWM still rounds the corners.
pub(crate) fn make_app_frame(hwnd: HWND) {
    with_behavior(hwnd, |b| b.frameless = true);
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let app = WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0;
        SetWindowLongPtrW(hwnd, GWL_STYLE, (style | app) as isize);
        // Without a frame margin DWM drops the shadow of a square-cornered window.
        let margins = MARGINS { cyBottomHeight: 1, ..Default::default() };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
    }
}

/// Extends DWM's frame across the entire client area ("sheet of glass") when a translucent system
/// backdrop (`Mica`, `MicaAlt`, `Acrylic`) is active, or restores the 1 px bottom margin for solid
/// windows so square corners keep their drop shadow.
pub(crate) fn set_backdrop_margins(hwnd: HWND, translucent: bool) {
    let margins = if translucent {
        MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }
    } else {
        MARGINS { cyBottomHeight: 1, ..Default::default() }
    };
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

fn is_frameless(key: isize) -> bool {
    BEHAVIORS.with(|map| map.borrow().get(&key).is_some_and(|b| b.frameless))
}

/// The resize hit code for `point`, `None` away from the window's edges. The top edge alone is
/// left to GPUI, which also hit-tests the caption there.
fn resize_hit(window: RECT, point: POINT, border: i32) -> Option<u32> {
    let left = point.x < window.left + border;
    let right = point.x >= window.right - border;
    let top = point.y < window.top + border;
    let bottom = point.y >= window.bottom - border;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, ..) => HTLEFT,
        (_, true, ..) => HTRIGHT,
        (_, _, _, true) => HTBOTTOM,
        _ => return None,
    })
}

/// Only a position change that asks for a z-order change is sent to the bottom. Turning a plain
/// move or resize (`SWP_NOZORDER`) into one hides the widget while "Show desktop" (Win+D) is
/// active, and it stays hidden until the desktop is toggled.
fn redirects_to_bottom(flags: SET_WINDOW_POS_FLAGS) -> bool {
    !flags.contains(SWP_NOZORDER)
}

fn update_ex_style(hwnd: HWND, add: WINDOW_EX_STYLE, remove: WINDOW_EX_STYLE) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ((ex & !remove.0) | add.0) as isize);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
    }
}

/// Tool window (no taskbar button, no Alt+Tab) that never takes activation, not even on click.
pub(crate) fn make_tool_no_activate(hwnd: HWND) {
    update_ex_style(hwnd, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_EX_APPWINDOW);
    with_behavior(hwnd, |b| b.no_activate = true);
}

/// Paint-only overlay: layered + transparent, so every click falls through it. With DWM's frame
/// off, a layered window still presents GPUI's DirectComposition content.
pub(crate) fn make_click_through(hwnd: HWND) {
    update_ex_style(hwnd, WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, WS_EX_APPWINDOW);
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
    }
}

/// No DWM frame shadow, border, rounded corners or show/hide transitions: without it a
/// transparent popup gets a milky band and rounded clipping over the desktop.
pub(crate) fn disable_dwm_frame(hwnd: HWND) {
    unsafe {
        let policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_NCRENDERING_POLICY, (&raw const policy).cast(), 4);
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
        let no_transitions = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, (&raw const no_transitions).cast(), 4);
    }
}

/// Desktop widget: owned by the shell's desktop window so "Show desktop" (Win+D) leaves it on
/// screen, and kept at the bottom of the z-order.
pub(crate) fn pin_to_desktop(hwnd: HWND) {
    with_behavior(hwnd, |b| b.bottom = true);
    own_by_desktop(hwnd, true);
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
    }
}

/// A desktop widget floats over every window while it is dragged out of the hub or moved, or
/// while its menu is open, then goes back to the bottom of the z-order.
///
/// Windows never makes a window owned by the desktop topmost, so it lets go of its owner while
/// floating.
pub(crate) fn set_floating(hwnd: HWND, floating: bool) {
    with_behavior(hwnd, |b| b.bottom = !floating);
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if floating {
            own_by_desktop(hwnd, false);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        } else {
            let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
            own_by_desktop(hwnd, true);
            let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
        }
    }
}

/// Makes the shell's desktop window (`Progman`) the window's owner, or drops the owner.
fn own_by_desktop(hwnd: HWND, owned: bool) {
    unsafe {
        let owner = if owned { FindWindowW(w!("Progman"), None).map_or(0, |p| p.0 as isize) } else { 0 };
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner);
    }
}

/// Takes the foreground for a passive window (its own menu needs keys and a click outside to
/// close it); `WS_EX_NOACTIVATE` only stops clicks from activating it.
pub(crate) fn activate(hwnd: HWND) {
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Client origin in physical screen px.
pub(crate) fn client_origin(hwnd: HWND) -> (i32, i32) {
    let (_, client) = rects(hwnd);
    (client.x, client.y)
}

pub(crate) fn set_topmost(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub(crate) fn scale(hwnd: HWND) -> f32 {
    dpi::scale_of(unsafe { GetDpiForWindow(hwnd) })
}

/// Physical offset of the client origin inside the window rectangle (GPUI keeps an invisible
/// resize border even on frameless windows).
pub(crate) fn client_offset(hwnd: HWND) -> (i32, i32) {
    let (window, client) = rects(hwnd);
    (client.x - window.left, client.y - window.top)
}

fn rects(hwnd: HWND) -> (RECT, POINT) {
    let mut window = RECT::default();
    let mut client = POINT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut window);
        let _ = ClientToScreen(hwnd, &mut client);
    }
    (window, client)
}

/// Moves the window so its client origin lands on `(x, y)` physical screen px. GPUI places a
/// `PopUp`'s client area 4 px above the requested origin (its border offset assumes a top
/// frame the window does not have).
pub(crate) fn align_client(hwnd: HWND, x: i32, y: i32) {
    let (window, client) = rects(hwnd);
    let (dx, dy) = (x - client.x, y - client.y);
    if dx != 0 || dy != 0 {
        unsafe {
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(hwnd, None, window.left + dx, window.top + dy, 0, 0, flags);
        }
    }
}

/// Freezes the window: it keeps showing its last frame while it moves, and GPUI neither hears
/// of the moves nor draws.
pub(crate) fn freeze(hwnd: HWND) {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    with_behavior(hwnd, |b| b.frozen = Some(Frozen { dpi, pending_dpi: None }));
}

/// Ends [`freeze`]: GPUI learns the DPI change it missed (with the size Windows would have
/// suggested), the window's new place, and draws again. Call it outside GPUI updates: GPUI
/// drops a resize that arrives while the app is borrowed.
pub(crate) fn thaw(hwnd: HWND) {
    let Some(frozen) = with_behavior(hwnd, |b| b.frozen.take()) else { return };
    unsafe {
        if let Some(dpi) = frozen.pending_dpi.filter(|d| *d != frozen.dpi) {
            let (window, _) = rects(hwnd);
            let grow = |v: i32| (v as f32 * dpi as f32 / frozen.dpi as f32).round() as i32;
            let suggested = RECT {
                left: window.left,
                top: window.top,
                right: window.left + grow(window.right - window.left),
                bottom: window.top + grow(window.bottom - window.top),
            };
            let wparam = WPARAM(((dpi << 16) | dpi) as usize);
            SendMessageW(hwnd, WM_DPICHANGED, Some(wparam), Some(LPARAM(&raw const suggested as isize)));
        }
        let (_, client) = rects(hwnd);
        SendMessageW(hwnd, WM_MOVE, None, Some(point_lparam(client.x, client.y)));
        // Frames skipped while frozen left GPUI dirty without a pending paint.
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE);
    }
}

/// `WM_MOVE`'s packing of a screen point: two signed 16-bit words, y high.
fn point_lparam(x: i32, y: i32) -> LPARAM {
    LPARAM((((y as u16 as u32) << 16) | x as u16 as u32) as isize)
}

/// Moves and sizes the window so its client area covers `(x, y, width, height)` physical px.
pub(crate) fn place_client(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) {
    let (dx, dy) = client_offset(hwnd);
    unsafe {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, None, x - dx, y - dy, width, height, flags);
    }
}

/// Moves and sizes the window so its client area is exactly `(x, y, width, height)` physical px,
/// whatever invisible frame GPUI keeps around it.
pub(crate) fn place_client_exact(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) {
    let (window, client_origin) = rects(hwnd);
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut client);
    }
    let extra_w = (window.right - window.left) - (client.right - client.left);
    let extra_h = (window.bottom - window.top) - (client.bottom - client.top);
    let (dx, dy) = (client_origin.x - window.left, client_origin.y - window.top);
    unsafe {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, None, x - dx, y - dy, width + extra_w, height + extra_h, flags);
    }
}

pub(crate) fn apply_region(hwnd: HWND, region: &Region) {
    crate::region::apply(hwnd, &region.to_physical(scale(hwnd), client_offset(hwnd)));
}

/// Shows without activation, keeping the window's z-band (topmost or bottom).
pub(crate) fn show_no_activate(hwnd: HWND, after: HWND) {
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, flags);
    }
}

/// Shows and activates a hidden app window with Windows' own restore motion (`maximized` opens
/// it maximized).
///
/// Windows plays its open motion only on a window's first show; a window shown again after
/// `SW_HIDE` just appears. Shown minimized first (no motion, its taskbar button appears), the
/// window comes up from its taskbar button like any restored app, on every open.
pub(crate) fn show_activate(hwnd: HWND, maximized: bool) {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        }
        let _ = ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED } else { SW_RESTORE });
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Minimizes to the taskbar with Windows' own motion (as a click on the taskbar button does).
pub(crate) fn minimize(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    }
}

pub(crate) fn is_minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

pub(crate) fn is_foreground(hwnd: HWND) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}

pub(crate) fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

pub(crate) fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frameless_window_resizes_from_inside_its_edges() {
        let window = RECT { left: 100, top: 100, right: 500, bottom: 400 };
        let hit = |x, y| resize_hit(window, POINT { x, y }, 6);
        assert_eq!(hit(100, 200), Some(HTLEFT));
        assert_eq!(hit(499, 200), Some(HTRIGHT));
        assert_eq!(hit(300, 399), Some(HTBOTTOM));
        assert_eq!(hit(102, 102), Some(HTTOPLEFT));
        assert_eq!(hit(497, 102), Some(HTTOPRIGHT));
        assert_eq!(hit(102, 397), Some(HTBOTTOMLEFT));
        assert_eq!(hit(497, 397), Some(HTBOTTOMRIGHT));
        assert_eq!(hit(106, 200), None);
        assert_eq!(hit(300, 102), None);
    }

    #[test]
    fn a_thawed_window_reports_points_left_of_and_above_the_primary_display() {
        let at = |x, y| {
            let l = point_lparam(x, y).0;
            (i32::from(l as u16 as i16), i32::from((l >> 16) as u16 as i16))
        };
        assert_eq!(at(-1500, -200), (-1500, -200));
        assert_eq!(at(3840, 1080), (3840, 1080));
    }

    #[test]
    fn plain_moves_and_resizes_keep_their_z_order() {
        assert!(!redirects_to_bottom(SWP_NOZORDER | SWP_NOACTIVATE));
        assert!(!redirects_to_bottom(SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER));
    }

    #[test]
    fn z_order_requests_go_to_the_bottom() {
        assert!(redirects_to_bottom(SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE));
        assert!(redirects_to_bottom(SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW));
    }
}
