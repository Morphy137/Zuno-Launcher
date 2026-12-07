//! Keeps the app catalog fresh: runs the short-lived helper process, reloads the cache it wrote,
//! and serves the cached icons to the webviews through the `zuno-icon` scheme.

use std::time::Duration;

use tauri::{
    AppHandle, Manager, Runtime,
    http::{Response, StatusCode, header},
};
use zuno_core::catalog::{helper, watch};

use crate::{hub, state::AppState};

pub const ICON_SCHEME: &str = "zuno-icon";

/// Explorer registers a new shortcut a moment after the file appears, so a scan right after the
/// notification can miss it. One more pass after this delay (a one-shot sleep, not a poll) settles it.
const SETTLE_DELAY: Duration = Duration::from_secs(8);

/// Window shown again after this long without a reconcile: the safety net behind the watchers.
const STALE_AFTER: Duration = Duration::from_secs(30 * 60);

/// Reconciles in the background. Concurrent requests coalesce into at most one extra run.
pub fn reconcile_in_background<R: Runtime>(app: &AppHandle<R>, reason: &'static str) {
    let state = app.state::<AppState>();
    if !state.begin_reconcile() {
        return;
    }
    // Settings shows the scan as busy.
    hub::emit(app);
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new().name("zuno-catalog-reconcile".into()).spawn(move || {
        loop {
            run_helper(&worker_app, reason);
            if !worker_app.state::<AppState>().finish_reconcile() {
                hub::emit(&worker_app);
                break;
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("cannot start catalog reconcile: {e}");
        app.state::<AppState>().finish_reconcile();
    }
}

fn run_helper<R: Runtime>(app: &AppHandle<R>, reason: &str) {
    let state = app.state::<AppState>();
    let started = std::time::Instant::now();
    let outcome = std::env::current_exe()
        .and_then(|exe| helper::spawn(&exe, state.cache.dir()))
        .and_then(|mut child| child.wait());
    match outcome {
        Ok(status) if status.success() => {
            state.reload_catalog();
            eprintln!("catalog reconciled ({reason}) in {:?}", started.elapsed());
            hub::emit(app);
        }
        Ok(status) => eprintln!("catalog helper exited with {status}"),
        Err(e) => eprintln!("catalog helper failed to run: {e}"),
    }
}

/// Starts the Start Menu / package watchers. Each debounced burst triggers a reconcile.
pub fn start_watchers<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    let watcher = watch::start(move |sources| {
        eprintln!("catalog change signal: {sources:?}");
        reconcile_in_background(&handle, "change notification");
        let later = handle.clone();
        let _ = std::thread::Builder::new().name("zuno-catalog-settle".into()).spawn(move || {
            std::thread::sleep(SETTLE_DELAY);
            reconcile_in_background(&later, "settle pass");
        });
    });
    eprintln!("catalog watchers started (package events: {})", watcher.package_events());
    app.manage(watcher);
}

/// Safety net for missed notifications: reconcile when the window comes back after a long gap.
pub fn reconcile_if_stale<R: Runtime>(app: &AppHandle<R>) {
    if app.state::<AppState>().reconcile_is_older_than(STALE_AFTER) {
        reconcile_in_background(app, "shown after a long time");
    }
}

/// `zuno-icon://<file>.png` (served as `http://zuno-icon.localhost/<file>` on Windows).
pub fn serve_icon<R: Runtime>(app: &AppHandle<R>, path: &str) -> Response<Vec<u8>> {
    let name = path.trim_start_matches('/');
    // `media-art/<generation>`: the current media artwork, kept in memory (never cached: the
    // generation numbers start over with every run).
    if name.starts_with("media-art/") {
        return match zuno_core::dock::media::artwork() {
            Some(art) => Response::builder()
                .header(header::CONTENT_TYPE, art.mime)
                .header(header::CACHE_CONTROL, "no-store")
                .body(art.bytes),
            None => Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()),
        }
        .expect("static response parts are valid");
    }
    let valid = name.ends_with(".png") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    let icons = app.state::<AppState>().cache.icons_dir();
    // `<stem>-<size>-light.png` exists only for packaged apps with a dark-glyph asset; every
    // other app draws the same icon on both schemes.
    let bytes = valid
        .then(|| {
            std::fs::read(icons.join(name))
                .or_else(|_| std::fs::read(icons.join(name.replace("-light.png", ".png"))))
                .ok()
        })
        .flatten();
    match bytes {
        Some(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, "image/png")
            // File names embed the fingerprint, so a given name never changes content.
            .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
            .body(bytes),
        None => Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()),
    }
    .expect("static response parts are valid")
}
