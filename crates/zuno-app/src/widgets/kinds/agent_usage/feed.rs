//! The data behind every surface. Logs are read in the background, only while the widget is
//! placed and one of its surfaces shows (every [`SHOWING`]), or while an alert is on (every
//! [`WATCHING`]). Otherwise no timer exists.
//!
//! The last snapshot is kept on disk ([`cache`]): after a restart the surfaces show it at once,
//! and once there is data a scan only ever replaces it in place.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use zuno_core::{
    agent_usage::{
        alerts::{self, Alert, Sent},
        cache::{self, Basis},
        report::{self, Snapshot},
        store::{Roots, Store as Logs, local_seconds, unix_now},
    },
    widgets::{AgentUsageSettings, WidgetKind},
};
use zuno_shell::gpui::{App, AppContext as _, Global, Task};
use zuno_ui::i18n::t_with;

use super::format::{money, tokens};
use crate::state::Store;

const SHOWING: Duration = Duration::from_secs(60);
const WATCHING: Duration = Duration::from_secs(600);

/// A surface that can show the widget.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Hub,
    Desktop,
    Dock,
}

#[derive(Default)]
struct Feed {
    visible: [bool; 3],
    settings: Option<AgentUsageSettings>,
    logs: Option<Arc<Mutex<Logs>>>,
    data: Option<Arc<Snapshot>>,
    /// The saved snapshot was looked for.
    loaded: bool,
    scanning: bool,
    /// Something changed during the scan: run another when it ends.
    again: bool,
    sent: Option<Sent>,
    timer: Option<Task<()>>,
}

impl Global for Feed {}

impl Feed {
    fn interval(&self) -> Option<Duration> {
        let settings = self.settings.as_ref()?;
        if self.visible.contains(&true) { Some(SHOWING) } else { settings.any_alert().then_some(WATCHING) }
    }
}

/// The last reading; `None` until the first one finishes.
pub fn data(cx: &App) -> Option<Arc<Snapshot>> {
    cx.try_global::<Feed>()?.data.clone()
}

pub fn set_visible(place: Place, visible: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.visible[place as usize] == visible {
        return;
    }
    let was = feed.visible.contains(&true);
    feed.visible[place as usize] = visible;
    if visible && !was {
        refresh(cx);
    } else if !visible {
        schedule(cx);
    }
}

/// Follows the config: the widget placed, removed or its settings changed.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let settings = config.widget_active(WidgetKind::AgentUsage).then(|| config.agent_usage().cloned()).flatten();
    let feed = cx.default_global::<Feed>();
    if feed.settings == settings {
        return;
    }
    feed.settings = settings;
    if feed.settings.is_none() {
        // Removed: free the history and stop.
        feed.logs = None;
        feed.data = None;
        feed.loaded = false;
        feed.timer = None;
        cx.refresh_windows();
        return;
    }
    load(cx);
    refresh(cx);
}

/// Shows the snapshot saved by the last run, if it was summed with these settings and nothing
/// newer arrived meanwhile.
fn load(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.loaded || feed.data.is_some() {
        return;
    }
    let (Some(settings), Some(file)) = (feed.settings.clone(), cache::file()) else { return };
    feed.loaded = true;
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move {
            let local = local_seconds(unix_now());
            let hour = (local.rem_euclid(86_400) / 3600) as usize;
            cache::load(&file, &Basis::of(&settings), local.div_euclid(86_400), hour)
        });
        let Some(snapshot) = read.await else { return };
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            if feed.data.is_none() && feed.settings.is_some() {
                feed.data = Some(Arc::new(snapshot));
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

fn refresh(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.interval().is_none() {
        feed.timer = None;
        return;
    }
    if feed.scanning {
        feed.again = true;
        return;
    }
    let Some(settings) = feed.settings.clone() else { return };
    feed.scanning = true;
    feed.timer = None;
    let logs = feed.logs.get_or_insert_with(|| Arc::new(Mutex::new(Logs::new(local_seconds)))).clone();
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move {
            let mut logs = logs.lock().unwrap_or_else(|e| e.into_inner());
            let now = unix_now();
            logs.scan(&Roots::of_user(&settings), now);
            (report::snapshot(logs.records(), logs.names(), &settings, now, local_seconds(now)), Basis::of(&settings))
        });
        let (snapshot, basis) = read.await;
        cx.update(|cx| finish(snapshot, basis, cx));
    })
    .detach();
}

fn finish(snapshot: Snapshot, basis: Basis, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.scanning = false;
    let Some(settings) = feed.settings.clone() else { return };
    let changed = feed.data.as_deref() != Some(&snapshot);
    if settings.any_alert() {
        alert(&snapshot, &settings, cx);
    }
    let feed = cx.default_global::<Feed>();
    if changed {
        let snapshot = Arc::new(snapshot);
        feed.data = Some(snapshot.clone());
        cx.refresh_windows();
        if let Some(file) = cache::file() {
            cx.background_spawn(async move { cache::save(&file, &basis, &snapshot) }).detach();
        }
    }
    if std::mem::take(&mut cx.default_global::<Feed>().again) {
        refresh(cx);
    } else {
        schedule(cx);
    }
}

fn schedule(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.scanning {
        return;
    }
    let Some(wait) = feed.interval() else {
        feed.timer = None;
        return;
    };
    let timer = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(refresh);
    });
    cx.default_global::<Feed>().timer = Some(timer);
}

// ---- Alerts ---------------------------------------------------------------------------------------

fn alert(snapshot: &Snapshot, settings: &AgentUsageSettings, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let before = *feed.sent.get_or_insert_with(Sent::load);
    let mut sent = before;
    let due = alerts::due(snapshot, settings, snapshot.usual_hour, &mut sent);
    feed.sent = Some(sent);
    let texts: Vec<_> = due.iter().map(|a| text(a, cx)).collect();
    cx.background_spawn(async move {
        if sent != before {
            sent.save();
        }
        for (title, body) in texts {
            if let Err(e) = crate::toast::show(&title, &body) {
                eprintln!("agent usage alert not shown: {e:?}");
            }
        }
    })
    .detach();
}

fn text(alert: &Alert, cx: &App) -> (String, String) {
    let t = |key: &str, params: &[(&str, &dyn std::fmt::Display)]| t_with(cx, key, params).to_string();
    match *alert {
        Alert::DailyLimit { spent, limit } => (
            t("widgets.agentUsage.notify.daily.title", &[("limit", &money(limit))]),
            t("widgets.agentUsage.notify.daily.body", &[("spent", &money(spent))]),
        ),
        Alert::Spike { last_hour, usual } => (
            t("widgets.agentUsage.notify.spike.title", &[]),
            t("widgets.agentUsage.notify.spike.body", &[("last", &money(last_hour)), ("usual", &money(usual))]),
        ),
        Alert::WeeklySummary { cost, tokens: count, sessions } => (
            t("widgets.agentUsage.notify.weekly.title", &[]),
            t(
                "widgets.agentUsage.notify.weekly.body",
                &[("cost", &money(cost)), ("tokens", &tokens(count)), ("sessions", &sessions)],
            ),
        ),
    }
}
