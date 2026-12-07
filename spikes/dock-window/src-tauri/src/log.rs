//! Minimal append-only log in %TEMP% (release builds have no console).

use std::{fs::OpenOptions, io::Write, sync::OnceLock, time::Instant};

static START: OnceLock<Instant> = OnceLock::new();

pub fn path() -> std::path::PathBuf {
    std::env::temp_dir().join("zuno-dock-spike.log")
}

pub fn init() {
    START.get_or_init(Instant::now);
    let _ = std::fs::remove_file(path());
}

pub fn line(msg: impl AsRef<str>) {
    let ms = START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0;
    let text = format!("[{ms:>10.1} ms] {}\n", msg.as_ref());
    eprint!("{text}");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path()) {
        let _ = f.write_all(text.as_bytes());
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log::line(format!($($arg)*)) };
}
