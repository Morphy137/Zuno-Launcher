//! WebView2 idle mitigations: a hidden webview is suspended with a low memory target and
//! resumed before its window is shown again. Must run on the UI thread (`with_webview`).

use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_3,
        ICoreWebView2_19, ICoreWebView2Controller, ICoreWebView2Settings3, ICoreWebView2Settings5,
        ICoreWebView2Settings6,
    },
    TrySuspendCompletedHandler,
};
use windows_core::Interface;

pub fn suspend(controller: &ICoreWebView2Controller) {
    let result = unsafe {
        // TrySuspend fails unless the controller itself is invisible.
        controller.SetIsVisible(false).and_then(|_| {
            let core = controller.CoreWebView2()?;
            core.cast::<ICoreWebView2_19>()?.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
            let done = TrySuspendCompletedHandler::create(Box::new(|hr, suspended| {
                if hr.is_err() || !suspended {
                    eprintln!("webview not suspended: {hr:?}");
                }
                Ok(())
            }));
            core.cast::<ICoreWebView2_3>()?.TrySuspend(&done)
        })
    };
    if let Err(e) = result {
        eprintln!("webview suspend failed: {e:?}");
    }
}

pub fn resume(controller: &ICoreWebView2Controller) {
    let result = unsafe {
        controller.CoreWebView2().and_then(|core| {
            core.cast::<ICoreWebView2_3>()?.Resume()?;
            core.cast::<ICoreWebView2_19>()?
                .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL)?;
            controller.SetIsVisible(true)
        })
    };
    if let Err(e) = result {
        eprintln!("webview resume failed: {e:?}");
    }
}

/// Removes browser behavior from a Zuno page: no default context menu, zoom, pinch or swipe
/// navigation, and in release builds no browser shortcuts (refresh, print, find, back) or DevTools.
/// Must run on the UI thread (`with_webview`).
pub fn harden(controller: &ICoreWebView2Controller) {
    let release = !cfg!(debug_assertions);
    let result = unsafe {
        controller.CoreWebView2().and_then(|core| {
            let settings = core.Settings()?;
            settings.SetAreDefaultContextMenusEnabled(false)?;
            settings.SetIsZoomControlEnabled(false)?;
            settings.SetIsStatusBarEnabled(false)?;
            settings.SetAreDevToolsEnabled(!release)?;
            settings.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(!release)?;
            settings.cast::<ICoreWebView2Settings5>()?.SetIsPinchZoomEnabled(false)?;
            settings.cast::<ICoreWebView2Settings6>()?.SetIsSwipeNavigationEnabled(false)
        })
    };
    if let Err(e) = result {
        eprintln!("webview settings failed: {e:?}");
    }
}

/// `ZUNO_ISOLATED` instances (automated checks) also get their own WebView2 data folder: Tauri
/// resolves it from the known folder, not from `LOCALAPPDATA`, so an isolated instance would
/// otherwise share the user's browser process. `ZUNO_DEVTOOLS_PORT` opens a remote debugging port.
pub fn isolate<'a, R: tauri::Runtime, M: tauri::Manager<R>>(
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
) -> tauri::WebviewWindowBuilder<'a, R, M> {
    let Some(local) = std::env::var_os("ZUNO_ISOLATED").and(std::env::var_os("LOCALAPPDATA")) else {
        return builder;
    };
    let builder = builder.data_directory(std::path::PathBuf::from(local).join("Zuno").join("WebView2"));
    match std::env::var("ZUNO_DEVTOOLS_PORT") {
        // Same defaults wry uses, plus the port; every window must pass identical arguments.
        Ok(port) => builder.additional_browser_args(&format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
             --autoplay-policy=no-user-gesture-required --remote-debugging-port={port}"
        )),
        Err(_) => builder,
    }
}

/// Memory target of a page that stays live while unseen (the collapsed dock): low lets WebView2
/// trim caches without suspending the page or hiding its surface, so the next reveal is instant.
pub fn set_low_memory(controller: &ICoreWebView2Controller, low: bool) {
    let level =
        if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
    let result = unsafe {
        controller.CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_19>()?.SetMemoryUsageTargetLevel(level))
    };
    if let Err(e) = result {
        eprintln!("webview memory target failed: {e:?}");
    }
}

/// Page zoom (Settings › Interface size): CSS pixels grow by `factor` on top of the display
/// scaling, so layout, pointer coordinates and `devicePixelRatio` stay consistent.
pub fn set_zoom(controller: &ICoreWebView2Controller, factor: f64) {
    if let Err(e) = unsafe { controller.SetZoomFactor(factor) } {
        eprintln!("webview zoom failed: {e:?}");
    }
}
