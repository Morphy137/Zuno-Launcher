//! Timing marks for the `docs/mvp.md` measurements, written to `%TEMP%\zuno-gpui.log` only when
//! `ZUNO_PERF=1`, so normal runs write nothing.

use std::{
    io::Write as _,
    sync::OnceLock,
    time::{Duration, Instant},
};

static START: OnceLock<Instant> = OnceLock::new();
/// When the last hub show was asked for (hotkey, tray, dock), for "hotkey → first hub pixels".
static HUB_REQUEST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
static ENABLED: OnceLock<bool> = OnceLock::new();

/// Call first thing in `main`.
pub fn mark_start() {
    START.get_or_init(Instant::now);
    ENABLED.get_or_init(|| std::env::var_os("ZUNO_PERF").is_some_and(|v| v == "1"));
}

pub fn since_start() -> Duration {
    START.get().map_or(Duration::ZERO, Instant::elapsed)
}

pub fn log(line: &str) {
    if !ENABLED.get().copied().unwrap_or(false) {
        return;
    }
    let path = std::env::temp_dir().join("zuno-gpui.log");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{:>8.1} ms\t{line}", since_start().as_secs_f64() * 1000.0);
    }
}

pub fn mark_hub_request() {
    if ENABLED.get().copied().unwrap_or(false) {
        *HUB_REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
}

/// The hub was uncloaked with a fresh frame: its first pixels are on screen.
pub fn mark_hub_revealed() {
    if let Some(at) = HUB_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).take() {
        log(&format!("hub first pixels {:.1} ms after the request", at.elapsed().as_secs_f64() * 1000.0));
    }
}
