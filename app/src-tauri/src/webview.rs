//! WebView2 idle mitigations: a hidden webview is suspended with a low memory target and
//! resumed before its window is shown again. Must run on the UI thread (`with_webview`).

use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_3,
        ICoreWebView2_19, ICoreWebView2Controller,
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
