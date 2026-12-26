//! Zuno keeps itself up to date: when it starts, or its window opens after a long while, it looks for
//! a new release, downloads it and lets its installer replace it. A failed version is not tried again
//! on its own, so a broken installer can never close Zuno over and over.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use zuno_core::update::{self, Attempt, Error, Release, Version};
use zuno_shell::gpui::{App, AppContext as _, Global, SharedString, Task};
use zuno_ui::i18n::{t, t_with};

use crate::{
    app::{Input, Inputs},
    state::Store,
    toast,
};

/// After start, so looking for a release never slows it down.
const START_DELAY: Duration = Duration::from_secs(3);
/// The network may come later than Zuno at sign-in.
const RETRIES: [Duration; 3] = [Duration::from_secs(30), Duration::from_secs(120), Duration::from_secs(900)];
/// Opening the window looks again after this long.
const STALE: Duration = Duration::from_secs(12 * 3600);
/// This soon after start nothing is lost by closing the window for a moment.
const JUST_STARTED: Duration = Duration::from_secs(60);
/// Between two looks at whether Zuno can be closed.
const QUIET_CHECK: Duration = Duration::from_secs(20);
/// The installer that started this Zuno is still ending.
const CLEANUP_DELAY: Duration = Duration::from_secs(30);
const TOAST_TAG: &str = "update";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Checking,
    /// Nothing newer is published.
    Latest,
    Downloading(Version),
    Ready(Version),
    Installing(Version),
    /// GitHub did not answer (or not with a release).
    Offline,
    Failed(Version),
}

struct Updater {
    stage: Stage,
    supported: bool,
    started: Instant,
    checked: Option<Instant>,
    /// The version whose installer did not work.
    failed: Option<Version>,
    ready: Option<(Release, PathBuf)>,
    /// The user asked for it: installed as soon as it is here.
    wanted: bool,
    /// The first check and the wait for a good moment to install.
    task: Option<Task<()>>,
}

impl Global for Updater {}

pub fn stage(cx: &App) -> Stage {
    cx.try_global::<Updater>().map(|u| u.stage.clone()).unwrap_or_default()
}

/// Whether this Zuno can update itself (a build run from its folder cannot).
pub fn supported(cx: &App) -> bool {
    cx.try_global::<Updater>().is_some_and(|u| u.supported)
}

/// The version waiting for the user or for a quiet moment.
pub fn offer(cx: &App) -> Option<Version> {
    match stage(cx) {
        Stage::Ready(version) | Stage::Failed(version) => Some(version),
        _ => None,
    }
}

/// What Settings says about it; the flag is true for a problem.
pub fn describe(cx: &App) -> (SharedString, bool) {
    let of = |key: &str, version: &Version| t_with(cx, key, &[("version", version)]);
    match stage(cx) {
        Stage::Idle => (t(cx, "update.idle"), false),
        Stage::Checking => (t(cx, "update.checking"), false),
        Stage::Latest => (t(cx, "update.latest"), false),
        Stage::Downloading(version) => (of("update.downloading", &version), false),
        Stage::Ready(version) => (of("update.ready", &version), false),
        Stage::Installing(version) => (of("update.installing", &version), false),
        Stage::Offline => (t(cx, "update.offline"), true),
        Stage::Failed(version) => (of("update.failed", &version), true),
    }
}

/// Called once when Zuno has started. True when an update closed an open window: show it again.
pub fn start(cx: &mut App) -> bool {
    let supported = update::is_supported();
    let attempt = supported.then(update::dir).flatten().and_then(|dir| Attempt::load(&dir));
    let failed = attempt.as_ref().filter(|a| !a.worked()).and_then(|a| Version::parse(&a.version));
    cx.set_global(Updater {
        stage: failed.map_or(Stage::Idle, Stage::Failed),
        supported,
        started: Instant::now(),
        checked: None,
        failed,
        ready: None,
        wanted: false,
        task: None,
    });
    if !supported {
        return false;
    }
    if attempt.as_ref().is_some_and(Attempt::worked) {
        let body = t_with(cx, "update.toast.done.body", &[("version", &Version::current())]);
        notify(&t(cx, "update.toast.done"), &body);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(CLEANUP_DELAY).await;
            // A new download may be there by now.
            if cx.update(|cx| cx.global::<Updater>().ready.is_none() && !matches!(stage(cx), Stage::Downloading(_))) {
                cx.background_spawn(async { update::clean() }).await;
            }
        })
        .detach();
    }
    if automatic(cx) {
        look_soon(cx);
    }
    attempt.is_some_and(|a| a.reopen)
}

fn automatic(cx: &App) -> bool {
    Store::of(cx).config.general.auto_update
}

fn look_soon(cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(START_DELAY).await;
        for wait in RETRIES {
            cx.update(|cx| {
                if automatic(cx) {
                    check(cx)
                }
            });
            cx.background_executor().timer(wait).await;
            if cx.update(|cx| stage(cx) != Stage::Offline || !automatic(cx)) {
                return;
            }
        }
        cx.update(|cx| {
            if automatic(cx) {
                check(cx)
            }
        });
    });
    cx.global_mut::<Updater>().task = Some(task);
}

/// The window opened: Zuno may have been running for days.
pub fn window_opened(cx: &mut App) {
    let stale =
        cx.try_global::<Updater>().is_some_and(|u| u.supported && u.checked.unwrap_or(u.started).elapsed() >= STALE);
    if stale && automatic(cx) {
        check(cx);
    }
}

fn set_stage(stage: Stage, cx: &mut App) {
    cx.global_mut::<Updater>().stage = stage;
    cx.global::<Inputs>().send(Input::Update);
}

/// Looks for a new release and downloads it.
pub fn check(cx: &mut App) {
    let updater = cx.global_mut::<Updater>();
    if !updater.supported
        || matches!(updater.stage, Stage::Checking | Stage::Downloading(_) | Stage::Ready(_) | Stage::Installing(_))
    {
        return;
    }
    updater.checked = Some(Instant::now());
    set_stage(Stage::Checking, cx);
    cx.spawn(async move |cx| {
        let latest = cx.background_spawn(async { update::latest() }).await;
        let release = match latest {
            Ok(release) if release.version > Version::current() => release,
            Ok(_) => return cx.update(|cx| set_stage(Stage::Latest, cx)),
            Err(e) => {
                eprintln!("no answer about updates: {e}");
                return cx.update(|cx| set_stage(Stage::Offline, cx));
            }
        };
        let version = release.version;
        cx.update(|cx| set_stage(Stage::Downloading(version), cx));
        let download = cx.background_spawn(async move {
            let dir = update::dir().ok_or_else(|| Error::File("no folder for updates".into()))?;
            release.download(&dir).map(|path| (release, path))
        });
        let result = download.await;
        cx.update(|cx| match result {
            Ok(ready) => {
                let updater = cx.global_mut::<Updater>();
                updater.ready = Some(ready);
                let failed = updater.failed == Some(version);
                set_stage(if failed { Stage::Failed(version) } else { Stage::Ready(version) }, cx);
            }
            Err(e) => {
                eprintln!("{version} not downloaded: {e}");
                set_stage(Stage::Offline, cx);
            }
        });
    })
    .detach();
}

/// The stage or the window changed: installs a waiting release when nobody would miss Zuno for the
/// few seconds it takes, or looks again later.
pub fn settle(window_shown: bool, cx: &mut App) {
    if !matches!(stage(cx), Stage::Ready(_)) {
        return;
    }
    if cx.global::<Updater>().wanted {
        return install(window_shown, cx);
    }
    if !automatic(cx) {
        return;
    }
    let in_use = window_shown && cx.global::<Updater>().started.elapsed() > JUST_STARTED;
    if !in_use && !focusing(cx) {
        return install(window_shown, cx);
    }
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(QUIET_CHECK).await;
        cx.update(|cx| cx.global::<Inputs>().send(Input::Update));
    });
    cx.global_mut::<Updater>().task = Some(task);
}

#[cfg(feature = "focus")]
fn focusing(cx: &App) -> bool {
    crate::widgets::kinds::focus::runtime::session(cx).is_some()
}

#[cfg(not(feature = "focus"))]
fn focusing(_: &App) -> bool {
    false
}

/// Hands over to the installer, which closes this Zuno and starts the new one.
pub fn install(window_shown: bool, cx: &mut App) {
    let updater = cx.global_mut::<Updater>();
    if matches!(updater.stage, Stage::Installing(_)) {
        return;
    }
    let Some((release, path)) = updater.ready.clone() else {
        // Failed in an earlier run: get it again first.
        updater.failed = None;
        updater.wanted = true;
        return check(cx);
    };
    let version = release.version;
    updater.task = None;
    set_stage(Stage::Installing(version), cx);
    notify(&t_with(cx, "update.toast.installing", &[("version", &version)]), &t(cx, "update.toast.installing.body"));
    cx.spawn(async move |cx| {
        let run = cx.background_spawn(async move {
            let dir = path.parent().map(PathBuf::from).unwrap_or_default();
            // Without the note a failure could not be told from a first try.
            match (Attempt { version: version.to_string(), reopen: window_shown }).save(&dir) {
                Ok(()) => release.install(&path),
                Err(e) => e,
            }
        });
        // Still here: the installer did not get to replace this Zuno.
        let error = run.await;
        eprintln!("{version} not installed: {error}");
        cx.update(|cx| {
            let updater = cx.global_mut::<Updater>();
            updater.failed = Some(version);
            updater.ready = None;
            updater.wanted = false;
            set_stage(Stage::Failed(version), cx);
        });
    })
    .detach();
}

fn notify(title: &str, body: &str) {
    if let Err(e) = toast::replace(TOAST_TAG, title, body) {
        eprintln!("update notification not shown: {e}");
    }
}
