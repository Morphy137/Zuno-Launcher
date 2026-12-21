//! Keeps the app catalog fresh: the scan runs in a short-lived helper process (this executable,
//! `zuno_core::catalog::helper`) that rewrites the cache; the cache folder's file watcher brings
//! the result into the [`Store`]. Runs at start, after Start Menu or package changes
//! (`zuno_core::catalog::watch`, plus one settle pass), when the hub shows after a long gap, and
//! from Settings › Apps.

use std::time::{Duration, Instant};

use zuno_core::catalog::{helper, watch};
use zuno_shell::gpui::{App, AsyncApp, BorrowAppContext as _, Global};

use crate::{
    app::{Input, Inputs},
    state::Store,
};

/// Explorer registers a new shortcut a moment after the file appears, so a scan right after the
/// notification can miss it. One more pass after this delay (a one-shot timer, not a poll) settles it.
const SETTLE_DELAY: Duration = Duration::from_secs(8);

/// The hub shown after this long without a scan rescans: the safety net behind the watchers.
const STALE_AFTER: Duration = Duration::from_secs(30 * 60);

/// Scan state. Requests while a scan runs coalesce into at most one more run.
pub struct CatalogSync {
    running: bool,
    again: bool,
    last: Instant,
    _watcher: watch::Watcher,
}

impl Global for CatalogSync {}

impl CatalogSync {
    pub fn busy(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|s| s.running)
    }
}

/// Starts the Start Menu and package watchers and the start-up scan.
pub fn start(cx: &mut App) {
    let inputs = cx.global::<Inputs>().clone();
    let watcher = watch::start(move |sources| {
        eprintln!("catalog change signal: {sources:?}");
        inputs.send(Input::CatalogChanged);
    });
    cx.set_global(CatalogSync { running: false, again: false, last: Instant::now(), _watcher: watcher });
    reconcile(cx, "startup");
}

/// A watcher saw a change: scan now and once more after [`SETTLE_DELAY`].
pub fn changed(cx: &mut App) {
    reconcile(cx, "change notification");
    cx.spawn(async move |cx: &mut AsyncApp| {
        cx.background_executor().timer(SETTLE_DELAY).await;
        cx.update(|cx| reconcile(cx, "settle pass"));
    })
    .detach();
}

/// Rescans when the last scan is older than [`STALE_AFTER`].
pub fn reconcile_if_stale(cx: &mut App) {
    if cx.try_global::<CatalogSync>().is_some_and(|s| !s.running && s.last.elapsed() > STALE_AFTER) {
        reconcile(cx, "shown after a long time");
    }
}

/// Scans in the background; Settings shows it as busy meanwhile.
pub fn reconcile(cx: &mut App, reason: &'static str) {
    if !cx.has_global::<CatalogSync>() {
        return;
    }
    let already = cx.update_global(|sync: &mut CatalogSync, _| {
        let already = sync.running;
        sync.running = true;
        sync.again |= already;
        already
    });
    if already {
        return;
    }
    cx.global::<Inputs>().send(Input::CatalogBusy);
    let cache_dir = Store::of(cx).cache().dir().to_path_buf();
    cx.spawn(async move |cx: &mut AsyncApp| {
        loop {
            let dir = cache_dir.clone();
            let started = Instant::now();
            let outcome = cx
                .background_executor()
                .spawn(async move { helper::spawn(&std::env::current_exe()?, &dir)?.wait() })
                .await;
            match outcome {
                Ok(status) if status.success() => eprintln!("catalog reconciled ({reason}) in {:?}", started.elapsed()),
                Ok(status) => eprintln!("catalog helper exited with {status}"),
                Err(e) => eprintln!("catalog helper not run: {e}"),
            }
            let again = cx.update(|cx| {
                cx.update_global(|sync: &mut CatalogSync, _| {
                    sync.last = Instant::now();
                    std::mem::take(&mut sync.again)
                })
            });
            if !again {
                break;
            }
        }
        cx.update(|cx| {
            cx.update_global(|sync: &mut CatalogSync, _| sync.running = false);
            // Reload now instead of waiting for the cache folder's watcher.
            let inputs = cx.global::<Inputs>();
            inputs.send(Input::FilesChanged);
            inputs.send(Input::CatalogBusy);
        });
    })
    .detach();
}
