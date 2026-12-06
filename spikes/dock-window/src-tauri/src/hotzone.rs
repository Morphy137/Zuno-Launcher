//! Native (no WebView) layered window that draws the micro notch and doubles as the edge hot zone.
//!
//! Per-pixel alpha drives hit-testing of layered windows: alpha 0 lets clicks through, so the
//! window only "exists" on the notch itself and on a 2 px band along the screen edge (alpha 1,
//! invisible). WM_MOUSEMOVE on it reveals the dock with no polling and no global hook.

use std::{
    cell::Cell,
    sync::atomic::{AtomicU64, Ordering},
};

use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
            SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            BLENDFUNCTION, DIB_RGB_COLORS,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{SHAppBarMessage, ABM_NEW, ABM_REMOVE, ABN_FULLSCREENAPP, APPBARDATA},
            WindowsAndMessaging::*,
        },
    },
};

use crate::{
    config::Hover,
    dock,
    geometry::{phys, NotchSpec, MICRO},
    log,
};

pub const TIMER_HIDE: usize = 1;
const WM_APP_REVEAL: u32 = WM_APP + 1;
const WM_APP_APPBAR: u32 = WM_APP + 2;
/// Invisible but hit-testable edge band, logical px.
const EDGE_BAND: f64 = 2.0;
const FILL: [u8; 3] = [0xF3, 0xF3, 0xF3];
/// Hairline outline: the micro notch grown by one logical px on each side.
const OUTLINE: NotchSpec = NotchSpec {
    width: MICRO.width + 2.0,
    height: MICRO.height + 1.0,
    shoulder: MICRO.shoulder,
    corner: MICRO.corner + 1.0,
};

pub static LL_EVENTS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static HOT: Cell<HWND> = Cell::new(HWND::default());
    static HOT_RECT: Cell<RECT> = Cell::new(RECT::default());
}

pub fn create(hover: Hover) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: w!("ZunoDockHotZone"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        if hover == Hover::LowLevelHook {
            // The hook detects hover; the notch must not intercept anything.
            ex |= WS_EX_TRANSPARENT;
        }
        let hwnd = CreateWindowExW(
            ex,
            w!("ZunoDockHotZone"),
            w!("Zuno dock hot zone"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )?;
        HOT.set(hwnd);

        // Appbar registration without ABM_SETPOS reserves no space; it only subscribes to
        // shell notifications such as ABN_FULLSCREENAPP (logged for comparison).
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            uCallbackMessage: WM_APP_APPBAR,
            ..Default::default()
        };
        SHAppBarMessage(ABM_NEW, &mut abd);

        if hover == Hover::LowLevelHook {
            SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), Some(instance), 0)?;
            log!("hover: WH_MOUSE_LL hook installed");
        } else {
            log!("hover: hot-zone window");
        }
        Ok(hwnd)
    }
}

pub fn destroy(hwnd: HWND) {
    unsafe {
        let mut abd = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() };
        SHAppBarMessage(ABM_REMOVE, &mut abd);
        let _ = DestroyWindow(hwnd);
    }
}

/// Repaints the notch for the given monitor top edge and DPI scale.
pub fn layout(hwnd: HWND, monitor: RECT, scale: f64, body_width: f64) -> Result<()> {
    let w = phys(body_width, scale);
    let h = phys(MICRO.height, scale);
    let x = monitor.left + (monitor.right - monitor.left - w) / 2;
    let y = monitor.top;
    HOT_RECT.set(RECT { left: x, top: y, right: x + w, bottom: y + h });

    let notch_x = (body_width - MICRO.width) / 2.0;
    let band_rows = phys(EDGE_BAND, scale);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for py in 0..h {
        for px in 0..w {
            let fill = MICRO.coverage(scale, px, py, notch_x, 0.0);
            let outline = OUTLINE.coverage(scale, px, py, notch_x - 1.0, 0.0) * 0.22;
            let alpha = fill + outline * (1.0 - fill);
            let i = ((py * w + px) * 4) as usize;
            if alpha <= 0.0 {
                if py < band_rows {
                    pixels[i + 3] = 1;
                }
                continue;
            }
            // Premultiplied BGRA; the outline colour is black so it only adds alpha.
            for c in 0..3 {
                pixels[i + c] = (FILL[2 - c] as f32 * fill).round() as u8;
            }
            pixels[i + 3] = (alpha * 255.0).round().max(1.0) as u8;
        }
    }
    unsafe { update_layered(hwnd, x, y, w, h, &pixels) }
}

unsafe fn update_layered(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]) -> Result<()> {
    let screen = GetDC(None);
    let mem = CreateCompatibleDC(Some(screen));
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let result = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bmp| {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
        let old = SelectObject(mem, bmp.into());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let r = UpdateLayeredWindow(
            hwnd,
            Some(screen),
            Some(&POINT { x, y }),
            Some(&SIZE { cx: w, cy: h }),
            Some(mem),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        r
    });
    let _ = DeleteDC(mem);
    ReleaseDC(None, screen);
    result
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE | WM_APP_REVEAL => {
            dock::reveal(dock::Trigger::Hover);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER if wparam.0 == TIMER_HIDE => {
            let _ = KillTimer(Some(hwnd), TIMER_HIDE);
            dock::on_hide_timer();
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            dock::relayout();
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => {
            dock::relayout();
            LRESULT(0)
        }
        WM_APP_APPBAR if wparam.0 == ABN_FULLSCREENAPP as usize => {
            log!("appbar: ABN_FULLSCREENAPP open={}", lparam.0 != 0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn ll_mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 == WM_MOUSEMOVE as usize {
        LL_EVENTS.fetch_add(1, Ordering::Relaxed);
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let r = HOT_RECT.get();
        let inside = info.pt.x >= r.left && info.pt.x < r.right && info.pt.y >= r.top && info.pt.y < r.bottom;
        if inside && dock::is_collapsed() {
            let _ = PostMessageW(Some(HOT.get()), WM_APP_REVEAL, WPARAM(0), LPARAM(0));
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}
