//! The data behind every surface. Logs are read in the background, only while the widget is
//! placed and visible (file notifications with [`SHOWING`] fallback), or while an alert is on (every
//! [`WATCHING`]). Otherwise no timer exists.
//!
//! The last snapshot is kept on disk ([`cache`]): after a restart the surfaces show it at once,
//! and once there is data a scan only ever replaces it in place.

mod watch;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use zuno_core::{
    agent_usage::{
        alerts::{self, Alert, Sent},
        cache::{self, Basis},
        limits::{self, Limit},
        report::{self, Snapshot},
        store::{Roots, Store as Logs, local_seconds, unix_now},
    },
    widgets::{AgentUsageSettings, WidgetKind},
};
use zuno_shell::gpui::{App, AppContext as _, Global, Task};
use zuno_ui::i18n::t_with;

use super::{
    currency,
    format::{duration, money, percent, tokens},
    ui::agent_name,
};
use crate::{state::Store, widgets::live};

const SHOWING: Duration = Duration::from_secs(60);
const WATCHING: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuotaStatus {
    #[default]
    Idle,
    Loading,
    Updated,
    Unavailable,
}

#[derive(Default)]
struct Feed {
    generation: u64,
    quota_generation: u64,
    changes: Option<(watch::Watch, Task<()>)>,
    expiry: Option<Task<()>>,
    quota_status: QuotaStatus,
    last_request: Option<Instant>,
    last_quota_paint: Option<Instant>,
    pending: Vec<Limit>,
    revision: u64,
    saved: Arc<Mutex<u64>>,
    visible: bool,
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
    /// File events can trigger many scans between the regular minute ticks.
    fn quota_paint_due(&self, now: Instant) -> bool {
        self.visible
            && self.data.as_ref().is_some_and(|data| !data.limits.is_empty())
            && self.last_quota_paint.is_none_or(|last| now.duration_since(last) >= SHOWING)
    }

    fn interval(&self) -> Option<Duration> {
        let settings = self.settings.as_ref()?;
        if self.visible { Some(SHOWING) } else { settings.any_alert().then_some(WATCHING) }
    }
}

/// The last reading; `None` until the first one finishes.
pub fn data(cx: &App) -> Option<Arc<Snapshot>> {
    cx.try_global::<Feed>()?.data.clone()
}

fn watch_sources(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if !feed.visible
        || !feed
            .settings
            .as_ref()
            .is_some_and(|s| zuno_core::agent_usage::Agent::ALL.into_iter().any(|agent| agent.is_on(s)))
    {
        feed.changes = None;
        feed.expiry = None;
        return;
    }
    if feed.changes.is_none() {
        let (tx, rx) = async_channel::bounded(1);
        let Some(watch) = watch::Watch::start(feed.settings.clone().unwrap(), tx) else { return };
        let task = cx.spawn(async move |cx| {
            while rx.recv().await.is_ok() {
                cx.update(refresh);
            }
        });
        cx.default_global::<Feed>().changes = Some((watch, task));
    }
    schedule_expiry(cx);
}

/// Drop expired limits in place, without forcing a disk scan at every reset.
fn schedule_expiry(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.expiry = None;
    if !feed.visible {
        return;
    }
    let Some(data) = &mut feed.data else { return };
    let now = unix_now();
    let expired = data.limits.iter().any(|v| v.resets_at <= now);
    if expired {
        Arc::make_mut(data).limits.retain(|v| v.resets_at > now);
    }
    let next = data.limits.iter().map(|v| v.resets_at).min();
    if expired {
        live::changed(WidgetKind::AgentUsage, cx);
    }
    if let Some(next) = next {
        let wait = Duration::from_secs((next - now) as u64);
        let timer = cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            cx.update(schedule_expiry);
        });
        cx.default_global::<Feed>().expiry = Some(timer);
    }
}

pub fn quota_status(cx: &App) -> QuotaStatus {
    cx.try_global::<Feed>().map_or(QuotaStatus::Idle, |f| f.quota_status)
}

/// Only a direct user action may contact the signed-in Codex client.
pub fn refresh_codex(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if !feed.settings.as_ref().is_some_and(|s| s.codex)
        || feed.quota_status == QuotaStatus::Loading
        || feed.last_request.is_some_and(|at| at.elapsed() < Duration::from_secs(15))
    {
        return;
    }
    feed.last_request = Some(Instant::now());
    feed.quota_status = QuotaStatus::Loading;
    let generation = feed.quota_generation;
    live::changed(WidgetKind::AgentUsage, cx);
    cx.spawn(async move |cx| {
        let samples = cx.background_spawn(async { limits::read_codex().unwrap_or_default() }).await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            if generation != feed.quota_generation {
                return;
            }
            if samples.is_empty() {
                feed.quota_status = QuotaStatus::Unavailable;
            } else {
                feed.quota_status = QuotaStatus::Updated;
                feed.pending = samples;
                if let Some(data) = &feed.data {
                    publish((**data).clone(), true, cx);
                    alert(cx);
                    schedule(cx);
                } else {
                    refresh(cx);
                }
            }
            live::changed(WidgetKind::AgentUsage, cx);
        });
        cx.background_executor().timer(Duration::from_secs(15)).await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            if feed.quota_generation == generation
                && feed.quota_status != QuotaStatus::Loading
                && feed.last_request.is_some_and(|at| at.elapsed() >= Duration::from_secs(15))
            {
                feed.quota_status = QuotaStatus::Idle;
                live::changed(WidgetKind::AgentUsage, cx);
            }
        });
    })
    .detach();
}

/// The first surface showing the widget appeared, or the last one went.
pub fn shown_changed(shown: bool, cx: &mut App) {
    cx.default_global::<Feed>().visible = shown;
    watch_sources(cx);
    if shown {
        refresh(cx);
    } else {
        schedule(cx);
    }
}

/// Follows the config: the widget placed, removed or its settings changed.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let settings = config.widget_active(WidgetKind::AgentUsage).then(|| config.agent_usage().cloned()).flatten();
    if let Some(settings) = &settings {
        currency::sync(&settings.currency, cx);
    }
    let feed = cx.default_global::<Feed>();
    if feed.settings == settings {
        return;
    }
    feed.quota_generation += 1;
    feed.quota_status = QuotaStatus::Idle;
    if feed.settings.as_ref().map(Basis::of) != settings.as_ref().map(Basis::of) {
        feed.generation += 1;
        feed.changes = None;
        feed.expiry = None;
        feed.pending.clear();
        feed.loaded = false;
        feed.data = None;
        feed.again = false;
        feed.scanning = false;
        feed.timer = None;
    }
    feed.settings = settings;
    if feed.settings.is_none() {
        // Removed: free the history and stop.
        feed.logs = None;
        feed.data = None;
        feed.loaded = false;
        feed.timer = None;
        live::changed(WidgetKind::AgentUsage, cx);
        return;
    }
    watch_sources(cx);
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
    let generation = feed.generation;
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move {
            let local = local_seconds(unix_now());
            let hour = (local.rem_euclid(86_400) / 3600) as usize;
            cache::load(&file, &Basis::of(&settings), local.div_euclid(86_400), hour)
        });
        let Some(snapshot) = read.await else { return };
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            if generation == feed.generation && feed.data.is_none() {
                let save = !feed.pending.is_empty();
                publish(snapshot, save, cx);
            }
        });
    })
    .detach();
}

fn refresh(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    // Nobody looks: only a first reading, so there is one to show at once later.
    if feed.interval().is_none() && feed.data.is_some() {
        feed.timer = None;
        return;
    }
    if feed.scanning {
        feed.again = true;
        return;
    }
    let Some(settings) = feed.settings.clone() else { return };
    currency::keep_fresh(&settings.currency, cx);
    let feed = cx.default_global::<Feed>();
    feed.scanning = true;
    let generation = feed.generation;
    feed.timer = None;
    let logs = feed.logs.get_or_insert_with(|| Arc::new(Mutex::new(Logs::new(local_seconds)))).clone();
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move {
            let mut logs = logs.lock().unwrap_or_else(|e| e.into_inner());
            let now = unix_now();
            logs.scan(&Roots::of_user(&settings), now);
            let mut snapshot = report::snapshot(logs.records(), logs.names(), &settings, now, local_seconds(now));
            snapshot.limits = logs.limits(unix_now(), &settings);
            snapshot
        });
        let snapshot = read.await;
        cx.update(|cx| finish(snapshot, generation, cx));
    })
    .detach();
}

fn reconcile(
    snapshot: &mut Snapshot,
    previous: impl Iterator<Item = Limit>,
    pending: impl IntoIterator<Item = Limit>,
    settings: &AgentUsageSettings,
    now: i64,
) {
    let incoming = std::mem::take(&mut snapshot.limits);
    let samples = previous.chain(incoming).chain(pending).filter(|v| v.agent.is_on(settings));
    limits::merge(&mut snapshot.limits, samples, now);
}

fn publish(mut snapshot: Snapshot, save: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(settings) = feed.settings.as_ref() else { return };
    let previous = feed.data.iter().flat_map(|s| s.limits.iter().copied());
    reconcile(&mut snapshot, previous, feed.pending.drain(..), settings, unix_now());
    let now = Instant::now();
    if feed.data.as_deref() == Some(&snapshot) {
        if feed.quota_paint_due(now) {
            feed.last_quota_paint = Some(now);
            live::changed(WidgetKind::AgentUsage, cx);
        }
        return;
    }
    feed.last_quota_paint = Some(now);
    let snapshot = Arc::new(snapshot);
    feed.data = Some(snapshot.clone());
    feed.revision += 1;
    let revision = feed.revision;
    let saved = feed.saved.clone();
    let basis = Basis::of(settings);
    live::changed(WidgetKind::AgentUsage, cx);
    schedule_expiry(cx);
    if save && let Some(file) = cache::file() {
        cx.background_spawn(async move {
            let mut last = saved.lock().unwrap_or_else(|e| e.into_inner());
            if revision > *last {
                cache::save(&file, &basis, &snapshot);
                *last = revision;
            }
        })
        .detach();
    }
}

fn finish(snapshot: Snapshot, generation: u64, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if generation != feed.generation {
        return;
    }
    feed.scanning = false;
    publish(snapshot, true, cx);
    alert(cx);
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

/// Tells what the last reading crossed.
fn alert(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let (Some(snapshot), Some(mut settings)) = (feed.data.clone(), feed.settings.clone()) else { return };
    if !settings.any_alert() {
        return;
    }
    // Usage is summed in dollars; a limit whose rate is unknown waits for it.
    match currency::in_dollars(settings.daily_limit, &settings.currency, cx) {
        Some(limit) => settings.daily_limit = limit,
        None => settings.alert_daily = false,
    }
    let feed = cx.default_global::<Feed>();
    let before = feed.sent.get_or_insert_with(Sent::load).clone();
    let mut sent = before.clone();
    let due = alerts::due(&snapshot, &settings, snapshot.usual_hour, unix_now(), &mut sent);
    feed.sent = Some(sent.clone());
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
        Alert::Limit(limit) => (
            t(
                "widgets.agentUsage.notify.limit.title",
                &[("agent", &agent_name(limit.agent)), ("percent", &percent(limit.used_percent))],
            ),
            t(
                "widgets.agentUsage.notify.limit.body",
                &[
                    ("window", &duration(i64::from(limit.window_minutes) * 60)),
                    ("time", &duration(limit.resets_at - unix_now())),
                ],
            ),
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

#[cfg(test)]
mod tests {
    use super::*;
    use zuno_core::agent_usage::Agent;

    #[test]
    fn unchanged_quota_clock_only_repaints_visible_limits_once_per_interval() {
        let now = Instant::now();
        let later = now + SHOWING;
        let mut feed = Feed { last_quota_paint: Some(now), ..Default::default() };
        feed.visible = true;
        feed.data = Some(Arc::new(Snapshot::default()));
        assert!(!feed.quota_paint_due(later));
        let limit =
            Limit { agent: Agent::Codex, window_minutes: 300, observed_at: 100, resets_at: 300, used_percent: 48. };
        feed.data = Some(Arc::new(Snapshot { limits: vec![limit], ..Default::default() }));
        assert!(!feed.quota_paint_due(later - Duration::from_millis(1)));
        assert!(feed.quota_paint_due(later));
        feed.last_quota_paint = Some(later);
        assert!(!feed.quota_paint_due(later + Duration::from_secs(1)));
        feed.visible = false;
        assert!(!feed.quota_paint_due(later + WATCHING));
    }

    #[test]
    fn late_scans_preserve_newer_limits_and_drop_disabled_or_expired_windows() {
        let old =
            Limit { agent: Agent::Codex, window_minutes: 300, observed_at: 100, resets_at: 300, used_percent: 48. };
        let fresh = Limit { observed_at: 120, used_percent: 50., ..old };
        let expired = Limit { window_minutes: 10080, resets_at: 160, ..old };
        let disabled = Limit { agent: Agent::ClaudeCode, ..old };
        let mut snapshot = Snapshot { limits: vec![old, expired, disabled], ..Default::default() };
        let settings = AgentUsageSettings { claude: false, ..Default::default() };
        reconcile(&mut snapshot, [fresh].into_iter(), [], &settings, 160);
        assert_eq!(snapshot.limits, [fresh]);
        let manual = Limit { observed_at: 180, used_percent: 62., ..old };
        reconcile(&mut snapshot, [].into_iter(), [manual], &settings, 200);
        assert_eq!(snapshot.limits, [manual]);
    }
}
