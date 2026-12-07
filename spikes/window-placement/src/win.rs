//! Window, process and monitor queries.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;

use serde::Serialize;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetWindow, GetWindowLongPtrW, GetWindowPlacement,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    IsZoomed, GWL_EXSTYLE, GW_OWNER, WINDOWPLACEMENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn from_win(r: RECT) -> Self {
        Self { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }
    pub fn max_delta(&self, o: &Rect) -> i32 {
        [self.x - o.x, self.y - o.y, self.w - o.w, self.h - o.h]
            .iter()
            .map(|d| d.abs())
            .max()
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Monitor {
    pub index: usize,
    pub device: String,
    pub primary: bool,
    pub rect: Rect,
    pub work: Rect,
    pub dpi: u32,
    #[serde(skip)]
    pub handle: isize,
}

/// Monitors ordered primary first, then left-to-right, top-to-bottom.
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn cb(h: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
        let out = &mut *(lp.0 as *mut Vec<HMONITOR>);
        out.push(h);
        BOOL(1)
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut handles as *mut _ as isize));
    }
    let mut list: Vec<Monitor> = handles.into_iter().filter_map(monitor_info).collect();
    list.sort_by_key(|m| (!m.primary, m.rect.x, m.rect.y));
    for (i, m) in list.iter_mut().enumerate() {
        m.index = i;
    }
    list
}

fn monitor_info(h: HMONITOR) -> Option<Monitor> {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(h, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
            return None;
        }
        let (mut dx, mut dy) = (0u32, 0u32);
        let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        Some(Monitor {
            index: 0,
            device: wstr(&info.szDevice),
            primary: info.monitorInfo.dwFlags & 1 != 0,
            rect: Rect::from_win(info.monitorInfo.rcMonitor),
            work: Rect::from_win(info.monitorInfo.rcWork),
            dpi: dx,
            handle: h.0 as isize,
        })
    }
}

pub fn monitor_handle(hwnd: HWND) -> isize {
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST).0 as isize }
}

pub fn monitor_of(hwnd: HWND, mons: &[Monitor]) -> Option<&Monitor> {
    let h = monitor_handle(hwnd);
    mons.iter().find(|m| m.handle == h)
}

/// DPI the window renders at; 96 for DPI-unaware windows (bitmap-stretched by DWM).
pub fn window_dpi(hwnd: HWND) -> u32 {
    unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }
}

fn wstr(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub fn hwnd_from(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

pub fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub fn title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn is_cloaked(hwnd: HWND) -> bool {
    let mut v: u32 = 0;
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut v as *mut _ as *mut c_void, 4).is_ok()
            && v != 0
    }
}

/// Alt-Tab style filter: visible, unowned, not a tool window, not cloaked.
/// Title is not required because many apps set it after the first show.
pub fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if GetWindow(hwnd, GW_OWNER).map(|o| !o.is_invalid()).unwrap_or(false) {
            return false;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0 {
            return false;
        }
    }
    if is_cloaked(hwnd) {
        return false;
    }
    let r = frame_bounds(hwnd);
    r.w > 0 && r.h > 0
}

pub fn app_windows() -> Vec<HWND> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let out = &mut *(lp.0 as *mut Vec<HWND>);
        if is_app_window(h) {
            out.push(h);
        }
        BOOL(1)
    }
    let mut v: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

pub fn app_window_set() -> HashSet<isize> {
    app_windows().into_iter().map(|h| h.0 as isize).collect()
}

/// Visible frame without the invisible resize borders (physical px, PMv2 process).
pub fn frame_bounds(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut _ as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_err()
        {
            let _ = GetWindowRect(hwnd, &mut r);
        }
    }
    Rect::from_win(r)
}

pub fn window_rect(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
    }
    Rect::from_win(r)
}

pub fn show_state(hwnd: HWND) -> &'static str {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            "minimized"
        } else if IsZoomed(hwnd).as_bool() {
            "maximized"
        } else {
            "normal"
        }
    }
}

/// Restore rect from WINDOWPLACEMENT (workspace coords), useful for minimized windows.
pub fn normal_rect(hwnd: HWND) -> Option<Rect> {
    let mut wp = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(hwnd, &mut wp).ok()? };
    Some(Rect::from_win(wp.rcNormalPosition))
}

pub fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = image_path_of(h);
        let _ = CloseHandle(h);
        r
    }
}

/// Works on a handle of a process that already exited (e.g. a launcher stub).
pub fn image_path_of(h: HANDLE) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

pub fn file_name_lower(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or("").to_ascii_lowercase()
}

pub fn exe_name(pid: u32) -> String {
    exe_path(pid).map(|p| file_name_lower(&p)).unwrap_or_default()
}

fn process_aumid(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = aumid_of(h);
        let _ = CloseHandle(h);
        r
    }
}

pub fn aumid_of(h: HANDLE) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let r = unsafe { GetApplicationUserModelId(h, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    (r.0 == 0).then(|| wstr(&buf))
}

fn window_prop_aumid(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let pv = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let p = PropVariantToStringAlloc(&pv).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.filter(|s| !s.is_empty())
    }
}

/// UWP apps are hosted in ApplicationFrameHost.exe; the real app owns a child CoreWindow.
pub fn hosted_child_pid(hwnd: HWND) -> Option<u32> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let st = &mut *(lp.0 as *mut (u32, u32));
        let p = pid_of(h);
        if p != st.0 {
            st.1 = p;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut st = (pid_of(hwnd), 0u32);
    unsafe {
        let _ = EnumChildWindows(Some(hwnd), Some(cb), LPARAM(&mut st as *mut _ as isize));
    }
    (st.1 != 0).then_some(st.1)
}

/// Explicit window AUMID, else the packaged process AUMID (UWP: the hosted child process).
pub fn aumid(hwnd: HWND) -> Option<String> {
    window_prop_aumid(hwnd)
        .or_else(|| process_aumid(pid_of(hwnd)))
        .or_else(|| hosted_child_pid(hwnd).and_then(process_aumid))
}

/// Process ids of `root` and all its descendants.
pub fn process_tree(root: u32) -> HashSet<u32> {
    let mut parents: HashMap<u32, Vec<u32>> = HashMap::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    parents.entry(e.th32ParentProcessID).or_default().push(e.th32ProcessID);
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    let mut out = HashSet::from([root]);
    let mut stack = vec![root];
    while let Some(p) = stack.pop() {
        for &c in parents.get(&p).into_iter().flatten() {
            if c != p && out.insert(c) {
                stack.push(c);
            }
        }
    }
    out
}

pub fn close(hwnd: HWND) {
    use windows::Win32::Foundation::{LPARAM as LP, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LP(0));
    }
}

/// Top-level window hosting the console of `pid`: the conhost window itself, or, when
/// Windows Terminal is the default terminal, the WT window that owns the ConPTY pseudo-window.
/// Detaches this process from its own console while probing.
pub fn console_host_window(pid: u32) -> Option<HWND> {
    use windows::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow, ATTACH_PARENT_PROCESS};
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOTOWNER};
    unsafe {
        let _ = FreeConsole();
        let found = if AttachConsole(pid).is_ok() {
            let h = GetConsoleWindow();
            let _ = FreeConsole();
            (!h.is_invalid()).then(|| GetAncestor(h, GA_ROOTOWNER))
        } else {
            None
        };
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        found.filter(|h| !h.is_invalid())
    }
}
