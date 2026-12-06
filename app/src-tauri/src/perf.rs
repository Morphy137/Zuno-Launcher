//! Opt-in timing for the performance budget: with `ZUNO_PERF=1` the main window reports its
//! first paint (since process start) and every warm show (since `show_all`) to
//! `%LOCALAPPDATA%\Zuno\perf.log`. Without the variable every call is a no-op.

use std::{
    io::Write,
    sync::{Mutex, OnceLock},
    time::Instant,
};

static START: OnceLock<Instant> = OnceLock::new();
static SHOWN_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn enabled() -> bool {
    std::env::var_os("ZUNO_PERF").is_some()
}

pub fn mark_start() {
    START.get_or_init(Instant::now);
}

pub fn mark_shown() {
    if enabled() {
        *SHOWN_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
}

/// Appends a free-form line (set launch timings).
pub fn log(line: &str) {
    if !enabled() {
        return;
    }
    let Some(dir) = zuno_core::catalog::CatalogCache::default_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("perf.log")) {
        let _ = writeln!(file, "{line}");
    }
}

/// `cold`: first paint after the page loaded. `warm`: first paint after a show.
pub fn report(kind: &str) {
    if !enabled() {
        return;
    }
    let elapsed = match kind {
        "cold" => START.get().map(Instant::elapsed),
        _ => SHOWN_AT.lock().unwrap_or_else(|e| e.into_inner()).take().map(|t| t.elapsed()),
    };
    let (Some(elapsed), Some(dir)) = (elapsed, zuno_core::catalog::CatalogCache::default_dir()) else { return };
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("perf.log")) {
        let _ = writeln!(file, "{kind}\t{:.1} ms", elapsed.as_secs_f64() * 1000.0);
    }
}
