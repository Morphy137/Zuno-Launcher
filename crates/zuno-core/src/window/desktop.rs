//! Running app windows (taskbar-style filter) and their identity, plus focusing one of them.

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId},
        System::{
            Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc},
            Threading::{
                GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::{
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::{
                EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW,
                GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SW_MINIMIZE, SW_RESTORE,
                SetForegroundWindow, ShowWindowAsync, SwitchToThisWindow, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, PWSTR},
};

use super::identity::WindowIdentity;

pub(crate) fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

fn is_cloaked(window: HWND) -> bool {
    let mut v: u32 = 0;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut v as *mut _ as *mut c_void, 4).is_ok() && v != 0 }
}

/// Taskbar-style filter: visible, not cloaked, unowned (or explicitly an app window), not a tool
/// or non-activating window.
fn is_app_window(window: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return false;
        }
        let ex = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
            return false;
        }
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if owned && ex & WS_EX_APPWINDOW.0 == 0 {
            return false;
        }
    }
    !is_cloaked(window)
}

/// Top-level app windows in z-order (topmost first). ~50 µs for a typical desktop.
pub fn app_windows() -> Vec<isize> {
    unsafe extern "system" fn collect(window: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<isize>) };
        // Zuno's own windows are never a launched app; querying them from a worker thread would
        // also wait on the UI thread.
        crate::ffi::guard(
            "window enumeration",
            || BOOL(1),
            || {
                if pid_of(window) != unsafe { GetCurrentProcessId() } && is_app_window(window) {
                    out.push(window.0 as isize);
                }
                BOOL(1)
            },
        )
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

/// True for a window the taskbar would show (see [`app_windows`]).
pub fn is_app(window: isize) -> bool {
    is_app_window(hwnd(window))
}

pub(crate) fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

fn with_process<T>(pid: u32, f: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = f(process);
        let _ = CloseHandle(process);
        result
    }
}

fn exe_path(pid: u32) -> Option<String> {
    with_process(pid, image_of)
}

fn process_aumid(pid: u32) -> Option<String> {
    with_process(pid, aumid_of)
}

/// Image path of a process handle; works after the process exited (e.g. a launcher stub).
pub(crate) fn image_of(process: HANDLE) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

/// AUMID of a packaged process handle.
pub(crate) fn aumid_of(process: HANDLE) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let r = unsafe { GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (r.0 == 0).then(|| String::from_utf16_lossy(&buf[..end]))
}

fn window_prop_aumid(window: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let text = PropVariantToStringAlloc(&value).ok()?;
        let s = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const c_void));
        s.filter(|s| !s.is_empty())
    }
}

/// UWP apps are hosted by ApplicationFrameHost.exe; the real app owns a child CoreWindow.
fn hosted_child_pid(window: HWND) -> Option<u32> {
    unsafe extern "system" fn find(child: HWND, state: LPARAM) -> BOOL {
        let state = unsafe { &mut *(state.0 as *mut (u32, u32)) };
        crate::ffi::guard(
            "child window enumeration",
            || BOOL(0),
            || {
                let pid = pid_of(child);
                if pid != state.0 {
                    state.1 = pid;
                    return BOOL(0);
                }
                BOOL(1)
            },
        )
    }
    let mut state = (pid_of(window), 0u32);
    unsafe {
        let _ = EnumChildWindows(Some(window), Some(find), LPARAM(&mut state as *mut _ as isize));
    }
    (state.1 != 0).then_some(state.1)
}

/// The process that runs the app behind a window: the owner, or the hosted app for a UWP frame
/// (`None` while that app is suspended).
pub(crate) fn app_pid(window: isize) -> Option<u32> {
    let window = hwnd(window);
    let pid = pid_of(window);
    let host = exe_path(pid).is_some_and(|p| p.to_lowercase().ends_with("\\applicationframehost.exe"));
    if host { hosted_child_pid(window) } else { Some(pid) }
}

/// Process image and AUMID of a window (~150 µs); callers cache it per window handle.
pub fn identify(window: isize) -> WindowIdentity {
    let window = hwnd(window);
    let pid = pid_of(window);
    let aumid = window_prop_aumid(window)
        .or_else(|| process_aumid(pid))
        .or_else(|| hosted_child_pid(window).and_then(process_aumid));
    WindowIdentity { exe: exe_path(pid).map(|p| p.to_lowercase()), aumid: aumid.map(|a| a.to_lowercase()) }
}

pub fn is_window(window: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(window))).as_bool() }
}

/// Brings `window` to the front, restoring it when minimized. The dock click is the last input
/// event, which allows our process to set the foreground window. Show calls are posted: a
/// synchronous one waits for the app's thread, so a hung app would freeze Zuno's UI thread.
pub fn activate(window: isize) {
    let window = hwnd(window);
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        if !SetForegroundWindow(window).as_bool() {
            SwitchToThisWindow(window, true);
        }
    }
}

pub fn minimize(window: isize) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(window), SW_MINIMIZE);
    }
}

/// Asks `window` to close, as its title bar's Close does (posted: the app may prompt or refuse).
pub fn close(window: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(window)), WM_CLOSE, Default::default(), Default::default());
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Duration};

    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        },
        core::w,
    };

    use super::*;
    use crate::placement::native;

    /// A visible top-level window of this process, owned by a thread that pumps no messages
    /// until `release` fires (like the UI thread while it waits for a lock).
    fn busy_window() -> (isize, mpsc::Sender<()>, thread::JoinHandle<()>) {
        let (made, window) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let owner = thread::spawn(move || unsafe {
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Zuno busy window"),
                WS_OVERLAPPEDWINDOW,
                -32000,
                -32000,
                200,
                100,
                None,
                None,
                None,
                None,
            )
            .expect("test window");
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            made.send(window.0 as isize).unwrap();
            let _ = released.recv();
            let _ = DestroyWindow(window);
        });
        (window.recv().unwrap(), release, owner)
    }

    #[test]
    fn reading_a_title_never_waits_for_the_window_thread() {
        let (window, release, owner) = busy_window();
        let (done, title) = mpsc::channel();
        thread::spawn(move || done.send(native::title(window)).unwrap());
        let read = title.recv_timeout(Duration::from_secs(2));
        release.send(()).unwrap();
        owner.join().unwrap();
        assert_eq!(read.as_deref(), Ok("Zuno busy window"), "title() blocked on a busy window thread");
    }

    #[test]
    fn own_windows_are_not_app_windows() {
        let (window, release, owner) = busy_window();
        let listed = app_windows().contains(&window);
        release.send(()).unwrap();
        owner.join().unwrap();
        assert!(!listed);
    }
}
