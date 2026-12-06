//! Short-lived helper process: scans the catalog and extracts icons, then exits. The shell,
//! icon handlers and decode buffers add ~75-100 MiB while it runs; keeping that out of the
//! resident app is what protects the idle-memory budget (S3).
//!
//! The app re-launches its own executable with [`HELPER_ARG`], so there is no second binary to
//! locate or ship. The helper talks to the app only through the cache folder and its exit code.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    time::Instant,
};

use super::{
    cache::{CatalogCache, Snapshot, reconcile},
    icons,
    scan::scan_apps,
};

/// First command-line argument that turns the app executable into the helper.
pub const HELPER_ARG: &str = "--catalog-helper";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

/// Runs the helper if `args` (the process arguments, program name included) ask for it.
/// Returns the exit code to use, or `None` for a normal app start.
pub fn run_if_requested(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some(HELPER_ARG) {
        return None;
    }
    let Some(dir) = args.get(2) else {
        eprintln!("usage: {HELPER_ARG} <cache-dir>");
        return Some(2);
    };
    Some(match reconcile_cache(&CatalogCache::new(dir)) {
        Ok(snapshot) => {
            eprintln!("catalog helper: {} apps", snapshot.apps.len());
            0
        }
        Err(e) => {
            eprintln!("catalog helper failed: {e}");
            1
        }
    })
}

/// Launches `exe` as the helper at low priority, without a console window.
pub fn spawn(exe: &Path, cache_dir: &Path) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;
    Command::new(exe)
        .arg(HELPER_ARG)
        .arg(cache_dir)
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
        .spawn()
}

/// Scan, merge with the cache by id and fingerprint, extract icons for what changed, drop icons
/// of vanished apps and write the new `catalog.json`.
pub fn reconcile_cache(cache: &CatalogCache) -> Result<Snapshot, String> {
    let started = Instant::now();
    let previous = cache.load();
    let fresh = scan_apps()?;
    let scanned = started.elapsed();
    let mut merged = reconcile(&previous.apps, fresh, |stem| cache.icons_exist(stem));
    icons::extract_all(cache, &mut merged.apps, &merged.needs_icons);
    cache.prune_icons(&merged.apps);
    let snapshot = Snapshot::new(merged.apps);
    cache.save(&snapshot).map_err(|e| e.to_string())?;
    eprintln!(
        "catalog helper: scan {scanned:?}, {} icon sets extracted, total {:?}",
        merged.needs_icons.len(),
        started.elapsed()
    );
    Ok(snapshot)
}

/// Where the helper writes: used by tests and tools that run it by hand.
pub fn default_cache() -> Option<PathBuf> {
    CatalogCache::default_dir()
}
