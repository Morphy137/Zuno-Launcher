//! The window: a fixed-size frame around the page of `installer/ui`, drawn by the WebView2 of Windows.

use std::{
    cell::RefCell,
    path::Path,
    sync::{Arc, Mutex, mpsc},
};

use serde_json::{Value, json};
use webview2_com::{
    CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_COLOR, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, CreateCoreWebView2EnvironmentWithOptions,
        GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Controller2,
        ICoreWebView2Environment, ICoreWebView2Settings3, ICoreWebView2Settings5,
    },
    WebMessageReceivedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{E_POINTER, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
                DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
            },
            Gdi::{CreateSolidBrush, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint},
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            Controls::MARGINS,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::ReleaseCapture,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
                GetMessageW, HTCAPTION, IDC_ARROW, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW, MSG,
                PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
                SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TranslateMessage,
                WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCLBUTTONDOWN,
                WM_SETFOCUS, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN, WS_EX_APPWINDOW,
                WS_MINIMIZEBOX, WS_SYSMENU,
            },
        },
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, w},
};

use crate::{
    setup::{self, Job, Options, Setup},
    system,
};

pub const CLASS: PCWSTR = w!("ZunoSetup");

/// The page's size at 100 %. It is the same on every screen of the installer.
const WIDTH: f32 = 1040.0;
const HEIGHT: f32 = 626.0;
/// #111016, the page's own background, so no white shows while it loads.
const BACKGROUND: [u8; 3] = [0x11, 0x10, 0x16];

const PAGE: &str = include_str!(concat!(env!("OUT_DIR"), "/page.html"));

/// Sent by `installer/zuno.nsi`: `wParam` is the progress, 0 to 100.
const WM_PROGRESS: u32 = WM_APP + 1;
/// NSIS ended with the exit code in `wParam`.
const WM_FINISHED: u32 = WM_APP + 2;
/// The page asks for something; handled outside WebView2's callback, which must not start a modal loop.
const WM_REQUEST: u32 = WM_APP + 3;

/// Shows the window even if the page never says it is ready.
const SHOW_TIMER: usize = 1;

struct State {
    page: Option<(ICoreWebView2Controller, ICoreWebView2)>,
    setup: Setup,
    options: Options,
    job: Arc<Mutex<Option<Job>>>,
    requests: Vec<Value>,
    working: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Runs `f` on the window's state. Never call out to Windows from inside: it may come back here.
fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|state| state.borrow_mut().as_mut().map(f))
}

/// Shows the window until it is closed; gives the job back when this PC cannot show it.
pub fn open(setup: Setup, job: Job, data: &Path) -> Result<(), Job> {
    let job = Arc::new(Mutex::new(Some(job)));
    let host = setup.to_json();
    STATE.set(Some(State {
        page: None,
        setup,
        options: Options::default(),
        job: job.clone(),
        requests: Vec::new(),
        working: false,
    }));
    let shown = has_webview() && show(host, data).is_ok();
    // Dropping the page ends its browser process, which lets go of its data folder.
    if let Some(Some((controller, _))) = with(|s| s.page.take()) {
        let _ = unsafe { controller.Close() };
    }
    STATE.set(None);
    match job.lock().expect("the job").take() {
        Some(job) if !shown => Err(job),
        _ => Ok(()),
    }
}

fn has_webview() -> bool {
    let mut version = PWSTR::null();
    // SAFETY: the version is freed by `take_pwstr`.
    unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }.is_ok()
        && !take_pwstr(version).is_empty()
}

fn show(mut host: Value, data: &Path) -> webview2_com::Result<()> {
    // SAFETY: plain Win32 calls on this thread with buffers that outlive them.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let (window, zoom) = create_window()?;
        host["zoom"] = json!(zoom);
        let html = PAGE.replacen("/*HOST*/null", &host.to_string().replace("</", "<\\/"), 1);
        if let Err(e) = attach_page(window, &html, data) {
            let _ = DestroyWindow(window);
            return Err(e);
        }
        SetTimer(Some(window), SHOW_TIMER, 4000, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// The hidden window, and how much smaller than its real size it had to be.
unsafe fn create_window() -> windows::core::Result<(HWND, f32)> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let [r, g, b] = BACKGROUND.map(u32::from);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: CreateSolidBrush(windows::Win32::Foundation::COLORREF(r | g << 8 | b << 16)),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);

        let mut pointer = POINT::default();
        let _ = GetCursorPos(&mut pointer);
        let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut _dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _dpi_y);
        let scale = dpi as f32 / 96.0;
        let area = place(info.rcWork, scale);
        let zoom = (area.right - area.left) as f32 / (WIDTH * scale);

        let title = HSTRING::from(setup::PRODUCT);
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS,
            &title,
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            None,
            None,
            Some(instance),
            None,
        )?;
        let (dark, round) = (1i32, DWMWCP_ROUND.0);
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
        // One pixel of frame is enough for Windows to cast the window's shadow.
        let _ = DwmExtendFrameIntoClientArea(window, &MARGINS { cyBottomHeight: 1, ..Default::default() });
        // Applies the borderless frame of WM_NCCALCSIZE.
        let keep = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(window, None, 0, 0, 0, 0, keep)?;
        Ok((window, zoom))
    }
}

/// The window centred in `work`, smaller only when it would not fit.
fn place(work: RECT, scale: f32) -> RECT {
    let (room_x, room_y) = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
    let scale = scale.min(room_x * 0.96 / WIDTH).min(room_y * 0.96 / HEIGHT);
    let (width, height) = ((WIDTH * scale).round() as i32, (HEIGHT * scale).round() as i32);
    let left = work.left + (work.right - work.left - width) / 2;
    let top = work.top + (work.bottom - work.top - height) / 2;
    RECT { left, top, right: left + width, bottom: top + height }
}

unsafe fn attach_page(window: HWND, html: &str, data: &Path) -> webview2_com::Result<()> {
    unsafe {
        let environment = environment(data)?;
        let controller = controller(window, &environment)?;
        let page = controller.CoreWebView2()?;
        let [r, g, b] = BACKGROUND;
        if let Ok(controller) = controller.cast::<ICoreWebView2Controller2>() {
            controller.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: r, G: g, B: b })?;
        }
        let settings = page.Settings()?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(cfg!(debug_assertions))?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings3>() {
            settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings5>() {
            settings.SetIsPinchZoomEnabled(false)?;
        }

        let mut token = 0;
        page.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, message| {
                let mut text = PWSTR::null();
                if let Some(message) = message
                    && message.TryGetWebMessageAsString(&mut text).is_ok()
                    && let Ok(request) = serde_json::from_str(&take_pwstr(text))
                {
                    with(|s| s.requests.push(request));
                    let _ = PostMessageW(Some(window), WM_REQUEST, WPARAM(0), LPARAM(0));
                }
                Ok(())
            })),
            &mut token,
        )?;
        let mut client = RECT::default();
        GetClientRect(window, &mut client)?;
        controller.SetBounds(client)?;
        with(|s| s.page = Some((controller, page.clone())));
        let html = CoTaskMemPWSTR::from(html);
        page.NavigateToString(*html.as_ref().as_pcwstr())?;
        Ok(())
    }
}

unsafe fn environment(data: &Path) -> webview2_com::Result<ICoreWebView2Environment> {
    let (sender, receiver) = mpsc::channel();
    let folder = HSTRING::from(data.join("webview").as_path());
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &handler) }
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |result, environment| {
            result?;
            let _ = sender.send(environment);
            Ok(())
        }),
    )?;
    Ok(receiver.recv().ok().flatten().ok_or_else(|| windows::core::Error::from(E_POINTER))?)
}

unsafe fn controller(
    window: HWND,
    environment: &ICoreWebView2Environment,
) -> webview2_com::Result<ICoreWebView2Controller> {
    let (sender, receiver) = mpsc::channel();
    let environment = environment.clone();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            unsafe { environment.CreateCoreWebView2Controller(window, &handler) }
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |result, controller| {
            result?;
            let _ = sender.send(controller);
            Ok(())
        }),
    )?;
    Ok(receiver.recv().ok().flatten().ok_or_else(|| windows::core::Error::from(E_POINTER))?)
}

fn page() -> Option<(ICoreWebView2Controller, ICoreWebView2)> {
    with(|s| s.page.clone()).flatten()
}

/// Sends an event to `receive` of `installer/ui/setup.js`.
fn tell(event: &Value) {
    if let Some((_, page)) = page() {
        let _ = unsafe { page.PostWebMessageAsJson(&HSTRING::from(event.to_string())) };
    }
}

fn reveal(window: HWND) {
    unsafe {
        let _ = KillTimer(Some(window), SHOW_TIMER);
        if !IsWindowVisible(window).as_bool() {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
        if let Some((controller, _)) = page() {
            // The page was made in a hidden window: it draws no frames until it is told otherwise.
            let _ = controller.SetIsVisible(false);
            let _ = controller.SetIsVisible(true);
            let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }
}

fn answer(window: HWND, request: &Value) {
    match request["cmd"].as_str().unwrap_or_default() {
        "ready" => reveal(window),
        "start" => start(window, Options::from_json(request)),
        "browse" => {
            if let Some(folder) = system::pick_folder(window) {
                let folder = with(|s| {
                    s.setup.choose_folder(folder);
                    s.setup.folder.display().to_string()
                });
                tell(&json!({ "event": "dir", "dir": folder }));
            }
        }
        "open" => {
            if let Some(folder) = with(|s| s.setup.folder.clone())
                && let Ok(zuno) = std::process::Command::new(folder.join("zuno.exe")).current_dir(&folder).spawn()
            {
                system::let_take_foreground(zuno.id());
            }
            close(window);
        }
        "drag" => unsafe {
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let _ = ReleaseCapture();
            let position = LPARAM(((at.y as i16 as u16 as isize) << 16) | at.x as i16 as u16 as isize);
            let _ = PostMessageW(Some(window), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), position);
        },
        "close" => close(window),
        _ => {}
    }
}

fn close(window: HWND) {
    let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

/// Runs NSIS out of the window's thread, so the tour goes on meanwhile.
fn start(window: HWND, options: Options) {
    let address = window.0 as isize;
    let Some((job, arguments)) = with(|s| {
        if std::mem::replace(&mut s.working, true) {
            return None;
        }
        s.options = options;
        Some((s.job.clone(), s.setup.arguments(options, address)))
    })
    .flatten() else {
        return;
    };
    std::thread::spawn(move || {
        let run = || -> std::io::Result<i32> {
            let guard = job.lock().expect("the job");
            let program = guard.as_ref().expect("a job while the window is open").program()?;
            setup::run(&program, &arguments)
        };
        let code = run().unwrap_or(-1);
        let window = HWND(address as *mut _);
        let _ = unsafe { PostMessageW(Some(window), WM_FINISHED, WPARAM(code as u32 as usize), LPARAM(0)) };
    });
}

extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: called by Windows with valid arguments for each message.
    unsafe {
        match message {
            // The page is the whole window: no caption, no borders.
            WM_NCCALCSIZE if wparam.0 != 0 => return LRESULT(0),
            // -1: do not paint the caption that is not there.
            WM_NCACTIVATE => return DefWindowProcW(window, message, wparam, LPARAM(-1)),
            WM_SIZE => {
                let mut client = RECT::default();
                if let Some((controller, _)) = page()
                    && GetClientRect(window, &mut client).is_ok()
                {
                    let _ = controller.SetBounds(client);
                }
            }
            WM_DPICHANGED => {
                let r = *(lparam.0 as *const RECT);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
                return LRESULT(0);
            }
            WM_SETFOCUS => {
                if let Some((controller, _)) = page() {
                    let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
            WM_TIMER if wparam.0 == SHOW_TIMER => reveal(window),
            WM_REQUEST => {
                for request in with(|s| std::mem::take(&mut s.requests)).unwrap_or_default() {
                    answer(window, &request);
                }
            }
            WM_PROGRESS => tell(&json!({ "event": "progress", "value": wparam.0.min(100) })),
            WM_FINISHED => {
                with(|s| s.working = false);
                let code = wparam.0 as u32 as i32;
                tell(&match code {
                    0 => json!({ "event": "done" }),
                    _ => json!({ "event": "error", "running": setup::is_still_running(code) }),
                });
            }
            // Half an installation is worse than waiting for it.
            WM_CLOSE if with(|s| s.working) == Some(true) => return LRESULT(0),
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_centred_at_its_size() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        assert_eq!(place(work, 1.0), RECT { left: 440, top: 207, right: 1480, bottom: 833 });
        let magnified = place(work, 1.5);
        assert_eq!((magnified.right - magnified.left, magnified.bottom - magnified.top), (1560, 939));
    }

    #[test]
    fn a_small_screen_scales_it_whole() {
        let r = place(RECT { left: 0, top: 0, right: 1366, bottom: 728 }, 1.25);
        let (width, height) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        assert!(height <= 728.0 && (width / height - WIDTH / HEIGHT).abs() < 0.01);
    }

    #[test]
    fn the_page_is_whole() {
        assert_eq!(PAGE.matches("/*HOST*/null").count(), 1);
        for left in ["/*CSS*/", "/*JS*/", "<!--LOGO-->"] {
            assert!(!PAGE.contains(left), "{left}");
        }
        // The limit of NavigateToString is 2 MB of UTF-16.
        assert!(PAGE.len() < 900_000);
    }
}
