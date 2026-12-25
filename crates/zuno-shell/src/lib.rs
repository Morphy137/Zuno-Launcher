//! Zuno's GPUI application shell: the window kinds (dock, dock shadow, hub, desktop widget), the
//! Win32 glue GPUI lacks (regions, activation, z-order, DWM, desktop pinning), global hotkeys, the
//! tray icon and single instance. Zuno's UI crates use GPUI through this crate's re-export, so the
//! pinned snapshot and its Windows quirks stay in one place.
//!
//! GPUI runs with a patched Windows backend (`patches/gpui-pre-windows-idle.patch`) so idle
//! windows do not redraw; see `docs/migration-gpui.md`.

#![cfg(windows)]

pub mod backdrop;
pub mod dpi;
pub mod hotkey;
pub mod instance;
pub mod region;
mod service;
mod surface;
mod win;

pub use gpui;
pub use gpui_platform;
pub use hotkey::Accelerator;
pub use instance::{Instance, InstanceGuard};
pub use region::{Region, Shape};
pub use service::{HotkeyError, ShellEvent, ShellService, TrayIcon, TrayItem, TrayOptions};
pub use surface::{Surface, SurfaceKind, SurfaceOptions};
pub use win::RESIZE_BORDER;

/// Per-process setup; call first in `main`, before any window exists. GPUI does not declare DPI
/// awareness itself (Zed relies on its manifest), and without it Windows bitmap-stretches every
/// window above 100 % and reports 96 DPI, so regions and offsets would be wrong.
pub fn init_process() {
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    // Fails harmlessly when a manifest already set it.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}
