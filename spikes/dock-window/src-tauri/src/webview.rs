//! WebView2 idle mitigations: suspend + low memory target while the dock is hidden.

use std::time::Instant;

use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller, ICoreWebView2_19, ICoreWebView2_3,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    },
    TrySuspendCompletedHandler,
};
use windows_core::Interface;

use crate::log;

pub fn suspend(controller: &ICoreWebView2Controller) {
    let started = Instant::now();
    let result = unsafe {
        // TrySuspend fails unless the controller itself is invisible.
        controller.SetIsVisible(false).and_then(|_| {
            let core = controller.CoreWebView2()?;
            core.cast::<ICoreWebView2_19>()?
                .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
            let handler = TrySuspendCompletedHandler::create(Box::new(move |hr, ok| {
                log!(
                    "webview: TrySuspend completed hr={hr:?} suspended={ok} in {:.1} ms",
                    started.elapsed().as_secs_f64() * 1000.0
                );
                Ok(())
            }));
            core.cast::<ICoreWebView2_3>()?.TrySuspend(&handler)
        })
    };
    if let Err(e) = result {
        log!("webview: suspend failed: {e:?}");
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
        log!("webview: resume failed: {e:?}");
    }
}
