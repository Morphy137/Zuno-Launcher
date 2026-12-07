//! Per-pixel-alpha popup windows painted with `UpdateLayeredWindow`. Layered windows hit-test on
//! alpha (0 lets clicks through) unless created click-through, so they are the cheapest way to
//! draw soft, shaped things outside a WebView.

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
            CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW, RegisterClassW,
            SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, ULW_ALPHA,
            UpdateLayeredWindow, WINDOW_EX_STYLE, WNDCLASSW, WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{PCWSTR, Result},
};

use crate::geometry::Bitmap;

pub(crate) fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut _)
}

pub struct LayeredWindow {
    raw: isize,
}

unsafe extern "system" fn default_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

impl LayeredWindow {
    /// A hidden topmost tool popup that never activates. `click_through` windows never receive
    /// mouse input at all; the others receive it wherever their alpha is non-zero.
    pub fn create(class: PCWSTR, click_through: bool, proc: WNDPROC) -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let wc = WNDCLASSW {
                lpfnWndProc: proc.or(Some(default_proc)),
                hInstance: instance,
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            // Fails harmlessly when the class already exists.
            RegisterClassW(&wc);
            let mut ex: WINDOW_EX_STYLE = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            if click_through {
                ex |= WS_EX_TRANSPARENT;
            }
            let hwnd = CreateWindowExW(ex, class, class, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
            Ok(Self { raw: hwnd.0 as isize })
        }
    }

    pub fn raw(&self) -> isize {
        self.raw
    }

    /// Repaints the whole window with `bmp`, its top-left at screen (x, y).
    pub fn update(&self, x: i32, y: i32, bmp: &Bitmap, alpha: u8) -> Result<()> {
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bmp.width,
                    biHeight: -bmp.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let result = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|dib| {
                std::ptr::copy_nonoverlapping(bmp.pixels.as_ptr(), bits as *mut u8, bmp.pixels.len());
                let old = SelectObject(mem, dib.into());
                let r = UpdateLayeredWindow(
                    hwnd(self.raw),
                    Some(screen),
                    Some(&POINT { x, y }),
                    Some(&SIZE { cx: bmp.width, cy: bmp.height }),
                    Some(mem),
                    Some(&POINT::default()),
                    COLORREF(0),
                    Some(&blend(alpha)),
                    ULW_ALPHA,
                );
                SelectObject(mem, old);
                let _ = DeleteObject(dib.into());
                r
            });
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            result
        }
    }

    /// Changes only the overall opacity; the painted pixels are kept.
    pub fn set_alpha(&self, alpha: u8) {
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd(self.raw),
                None,
                None,
                None,
                None,
                None,
                COLORREF(0),
                Some(&blend(alpha)),
                ULW_ALPHA,
            );
        }
    }

    /// Puts a shown window back on top of the topmost band, without showing or activating it.
    pub fn raise(&self) {
        unsafe {
            let _ =
                SetWindowPos(hwnd(self.raw), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Shows without activating, topmost, right below `above` when given.
    pub fn show(&self, above: Option<isize>) {
        unsafe {
            let after = above.map(hwnd).unwrap_or(HWND_TOPMOST);
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(hwnd(self.raw), Some(after), 0, 0, 0, 0, flags);
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(hwnd(self.raw), SW_HIDE);
        }
    }
}

impl Drop for LayeredWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(hwnd(self.raw));
        }
    }
}

fn blend(alpha: u8) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
        ..Default::default()
    }
}
