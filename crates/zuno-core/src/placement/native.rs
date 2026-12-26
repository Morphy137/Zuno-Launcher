//! Win32 side of placement: displays with stable ids, window frames and show states, moving a
//! window so its visible frame matches a target, process trees and the console host probe.
//! Geometry is physical pixels; the process must be Per-Monitor-V2 DPI aware (Zuno's
//! manifest declares it).

use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};

use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
            GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
        },
        Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
                MONITORINFOEXW, MonitorFromWindow,
            },
        },
        System::{
            Console::{ATTACH_PARENT_PROCESS, AttachConsole, FreeConsole, GetConsoleCP, GetConsoleWindow},
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
        },
        UI::{
            HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{
                GA_ROOTOWNER, GetAncestor, GetWindowPlacement, GetWindowRect, InternalGetWindowText, IsIconic,
                IsZoomed, SW_RESTORE, SW_SHOWMAXIMIZED, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
                ShowWindow, WINDOWPLACEMENT,
            },
        },
    },
    core::BOOL,
};

use super::layout::{Display, Frame, sort_displays};
use crate::window::desktop::{self, hwnd, pid_of};

fn frame_of(r: RECT) -> Frame {
    Frame::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// ---- Displays --------------------------------------------------------------------------------

/// Connected displays, primary first. Ids are `QueryDisplayConfig` target device paths, stable
/// across reboots and re-plugging, unlike `\\.\DISPLAYn` names or enumeration order.
pub fn displays() -> Vec<Display> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HMONITOR>)).push(monitor) };
        BOOL(1)
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut handles as *mut _ as isize));
    }
    let paths = device_paths();
    let mut list: Vec<Display> = handles
        .into_iter()
        .filter_map(|h| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            unsafe { GetMonitorInfoW(h, &mut info as *mut _ as *mut MONITORINFO) }.as_bool().then_some(())?;
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = unsafe { GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) };
            let gdi = wide(&info.szDevice);
            Some(Display {
                id: paths.get(&gdi.to_lowercase()).cloned().unwrap_or(gdi),
                primary: info.monitorInfo.dwFlags & 1 != 0,
                bounds: frame_of(info.monitorInfo.rcMonitor),
                work: frame_of(info.monitorInfo.rcWork),
                dpi,
                handle: h.0 as isize,
            })
        })
        .collect();
    sort_displays(&mut list);
    list
}

/// GDI device name (lower-cased `\\.\display1`) → target device path, for active paths.
fn device_paths() -> HashMap<String, String> {
    let mut out = HashMap::new();
    unsafe {
        let (mut n_paths, mut n_modes) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modes) != ERROR_SUCCESS {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n_paths as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); n_modes as usize];
        let status = QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut n_paths,
            paths.as_mut_ptr(),
            &mut n_modes,
            modes.as_mut_ptr(),
            None,
        );
        if status != ERROR_SUCCESS {
            return out;
        }
        for path in &paths[..n_paths as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0
                || DisplayConfigGetDeviceInfo(&mut target.header) != 0
            {
                continue;
            }
            let device_path = wide(&target.monitorDevicePath);
            if !device_path.is_empty() {
                // Cloned outputs share a source: the first target names it.
                out.entry(wide(&source.viewGdiDeviceName).to_lowercase()).or_insert(device_path);
            }
        }
    }
    out
}

/// Index of the display `window` is on (most of it), among `displays`.
pub fn display_of(window: isize, displays: &[Display]) -> Option<usize> {
    let monitor = unsafe { MonitorFromWindow(hwnd(window), MONITOR_DEFAULTTONEAREST) }.0 as isize;
    displays.iter().position(|d| d.handle == monitor)
}

// ---- Window frames ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowState {
    Normal,
    Minimized,
    Maximized,
}

pub fn show_state(window: isize) -> ShowState {
    let window = hwnd(window);
    unsafe {
        if IsIconic(window).as_bool() {
            ShowState::Minimized
        } else if IsZoomed(window).as_bool() {
            ShowState::Maximized
        } else {
            ShowState::Normal
        }
    }
}

/// Visible frame without the invisible resize borders.
pub fn frame_bounds(window: isize) -> Frame {
    let mut r = RECT::default();
    unsafe {
        let window = hwnd(window);
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut _ as *mut _,
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            let _ = GetWindowRect(window, &mut r);
        }
    }
    frame_of(r)
}

/// Visible frames of the app windows that are not minimized, topmost first.
pub fn app_frames() -> Vec<Frame> {
    desktop::app_windows().into_iter().filter(|&w| !unsafe { IsIconic(hwnd(w)) }.as_bool()).map(frame_bounds).collect()
}

fn window_rect(window: isize) -> Frame {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd(window), &mut r);
    }
    frame_of(r)
}

/// Visible frame of the window's restored state: its current frame when normal, else the
/// restore rect (`rcNormalPosition`, workspace coordinates) minus the invisible borders, which
/// cannot be measured on a minimized or maximized window and are estimated from its DPI.
pub fn restore_frame(window: isize, displays: &[Display]) -> Frame {
    if show_state(window) == ShowState::Normal {
        return frame_bounds(window);
    }
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    if unsafe { GetWindowPlacement(hwnd(window), &mut placement) }.is_err() {
        return frame_bounds(window);
    }
    let r = frame_of(placement.rcNormalPosition);
    // Workspace coordinates start at the primary monitor's work area (the primary monitor's
    // bounds start at the screen origin).
    let origin = displays.iter().find(|d| d.primary).map_or(Frame::default(), |d| d.work);
    let border = super::layout::scale(7, 96, unsafe { GetDpiForWindow(hwnd(window)) }.max(96));
    Frame::new(r.x + origin.x + border, r.y + origin.y, r.width - 2 * border, r.height - border)
}

/// The window's caption. `InternalGetWindowText` never sends `WM_GETTEXT`: `GetWindowTextW` does
/// for windows of this process, which blocks while their thread is busy (a deadlock when that
/// thread waits for a lock the caller holds).
pub fn title(window: isize) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { InternalGetWindowText(hwnd(window), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Outcome of [`place`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub passes: u32,
    /// The visible frame matches the target (within 1 px), or the window is maximized on the
    /// target display.
    pub exact: bool,
}

/// Moves `window` so its visible frame is `target` (restoring it first when minimized or
/// maximized), then maximizes it when asked. Errors when Windows refuses the move (an elevated
/// window, UIPI).
pub fn place(window: isize, target: Frame, maximized: bool) -> windows::core::Result<Placed> {
    let raw = window;
    let window = hwnd(window);
    unsafe {
        if IsIconic(window).as_bool() || IsZoomed(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
    }
    let mut passes = 0;
    // The first move is sometimes partly ignored right after a window appears, and the invisible
    // borders change with the DPI when the window crosses monitors: re-measure and re-apply.
    for _ in 0..3 {
        passes += 1;
        let (outer, visible) = (window_rect(raw), frame_bounds(raw));
        let (left, top) = (visible.x - outer.x, visible.y - outer.y);
        let right = (outer.x + outer.width) - (visible.x + visible.width);
        let bottom = (outer.y + outer.height) - (visible.y + visible.height);
        unsafe {
            SetWindowPos(
                window,
                None,
                target.x - left,
                target.y - top,
                target.width + left + right,
                target.height + top + bottom,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )?;
        }
        if frame_bounds(raw).max_delta(&target) <= 1 {
            break;
        }
    }
    let exact = frame_bounds(raw).max_delta(&target) <= 1;
    if maximized {
        // Maximizes on the monitor the window now sits on; the restore rect stays at `target`.
        unsafe {
            let _ = ShowWindow(window, SW_SHOWMAXIMIZED);
        }
    }
    Ok(Placed { passes, exact: if maximized { show_state(raw) == ShowState::Maximized } else { exact } })
}

/// Is the window where the layout wants it (2 px tolerance)?
pub fn is_at(window: isize, target: Frame, maximized: bool, display: isize) -> bool {
    match show_state(window) {
        ShowState::Maximized => {
            maximized && unsafe { MonitorFromWindow(hwnd(window), MONITOR_DEFAULTTONEAREST) }.0 as isize == display
        }
        ShowState::Normal => !maximized && frame_bounds(window).max_delta(&target) <= 2,
        ShowState::Minimized => false,
    }
}

// ---- Processes -------------------------------------------------------------------------------

/// One snapshot of the process table, to ask "is this pid a descendant of that one" (~6 ms).
pub struct ProcessTree {
    children: HashMap<u32, Vec<u32>>,
}

impl ProcessTree {
    pub fn snapshot() -> Self {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
                if Process32FirstW(snap, &mut e).is_ok() {
                    loop {
                        children.entry(e.th32ParentProcessID).or_default().push(e.th32ProcessID);
                        if Process32NextW(snap, &mut e).is_err() {
                            break;
                        }
                    }
                }
                let _ = CloseHandle(snap);
            }
        }
        Self { children }
    }

    /// `root` and all its descendants.
    pub fn descendants(&self, root: u32) -> HashSet<u32> {
        let mut out = HashSet::from([root]);
        let mut stack = vec![root];
        while let Some(p) = stack.pop() {
            for &c in self.children.get(&p).into_iter().flatten() {
                if out.insert(c) {
                    stack.push(c);
                }
            }
        }
        out
    }
}

pub fn window_pid(window: isize) -> u32 {
    pid_of(hwnd(window))
}

/// The console API is per process: concurrent probes would detach each other.
static CONSOLE: Mutex<()> = Mutex::new(());

/// Top-level window hosting the console of `pid`: the conhost window itself, or, with Windows
/// Terminal as the default terminal, the WT window that owns the ConPTY pseudo-window (~250 µs).
pub fn console_host_window(pid: u32) -> Option<isize> {
    let _guard = CONSOLE.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        // A pseudo console (ConPTY) has no window of its own: ask for its code page instead.
        let had_console = GetConsoleCP() != 0;
        if had_console {
            let _ = FreeConsole();
        }
        let found = if AttachConsole(pid).is_ok() {
            let console = GetConsoleWindow();
            let _ = FreeConsole();
            (!console.is_invalid()).then(|| GetAncestor(console, GA_ROOTOWNER))
        } else {
            None
        };
        if had_console {
            // Dev builds run from a terminal: give the console back.
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        found.filter(|h| !h.is_invalid()).map(|h: HWND| h.0 as isize)
    }
}
