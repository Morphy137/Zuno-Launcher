//! The data behind every surface of the Service status widget. Nothing runs until the widget is
//! placed (panel, desktop or dock); then every official page is read at the interval of the
//! settings and every URL at its own, one timer waking at the next due check. Removing the widget
//! drops the state and the timer.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use zuno_core::{
    net::{
        backoff,
        cache::Cache,
        http::{self, Error, Request},
        time::{local_day, unix_now},
    },
    service_status::{
        Health, Incident, Reading, Series,
        alerts::{Alert, Kind, Rules, Tracker},
        history::{self, History},
        probe, statuspage,
    },
    widgets::{
        QuietHours, ServiceStatusSettings, WidgetKind,
        quiet::local_minute,
        service_status::{Official, UrlCheck},
    },
};
use zuno_shell::gpui::{App, AppContext as _, Global, Task};
use zuno_ui::i18n::{t, t_with};

use crate::{brand::Brand, state::Store};

/// Longest wait after repeated failures to reach a page.
const BACKOFF_CAP: Duration = Duration::from_secs(900);
/// The incident history of a status page changes slowly.
const INCIDENTS_EVERY: i64 = 600;
const SAVE_EVERY: Duration = Duration::from_secs(300);

/// Where a row's mark comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logo {
    /// The service's app icon or bundled brand icon.
    Brand(Brand),
    /// A statuspage without a bundled mark.
    Server,
    /// A URL of the user's: a site...
    Globe,
}

/// One service as the surfaces draw it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub logo: Logo,
    pub official: bool,
    /// `status.claude.com`, or `GET · expects 200 · every 1 min`'s parts are built by the settings.
    pub host: String,
    pub health: Health,
    /// The most serious open incident.
    pub incident: Option<Incident>,
    pub description: String,
    pub series: Series,
    pub latency_ms: Option<u32>,
    /// Page the "open" arrow goes to.
    pub link: String,
    /// Read at least once.
    pub known: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub rows: Vec<Row>,
    /// Unix seconds of the latest check.
    pub checked_at: i64,
    pub range_days: u32,
}

impl Overview {
    /// The row to put first: the worst health, the longest running incident among equals.
    pub fn worst(&self) -> Option<&Row> {
        self.rows.iter().filter(|r| r.health.is_problem()).max_by(|a, b| {
            a.health.cmp(&b.health).then_with(|| {
                let started = |r: &Row| r.incident.as_ref().map_or(i64::MAX, |i| i.started);
                started(b).cmp(&started(a))
            })
        })
    }

    pub fn problems(&self) -> usize {
        self.rows.iter().filter(|r| r.health.is_problem()).count()
    }

    /// Mean uptime of the rows that have one.
    pub fn uptime(&self) -> Option<f32> {
        // The official pages only: the user's URLs have their own values (and start empty).
        let values: Vec<f32> = self.official().filter_map(|r| r.series.uptime).collect();
        (!values.is_empty()).then(|| values.iter().sum::<f32>() / values.len() as f32)
    }

    pub fn official(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.official)
    }

    pub fn urls(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| !r.official)
    }
}

#[derive(Default)]
struct Feed {
    settings: Option<ServiceStatusSettings>,
    readings: HashMap<String, Reading>,
    /// Incident history per official id: when it was read and what it said.
    incidents: HashMap<String, (i64, Vec<Incident>)>,
    history: History,
    history_path: Option<PathBuf>,
    history_dirty: bool,
    saved_at: Option<Instant>,
    tracker: Tracker,
    cache: Arc<Mutex<Cache>>,
    due: HashMap<String, Instant>,
    inflight: HashSet<String>,
    failures: HashMap<String, u32>,
    timer: Option<Task<()>>,
}

impl Global for Feed {}

pub fn logo_of(official: &Official) -> Logo {
    match official.id.as_str() {
        "claude" => Logo::Brand(Brand::Claude),
        "github" => Logo::Brand(Brand::GitHub),
        "discord" => Logo::Brand(Brand::Discord),
        "openai" => Logo::Brand(Brand::OpenAi),
        "cloudflare" => Logo::Brand(Brand::Cloudflare),
        _ => Logo::Server,
    }
}

/// The current picture, `None` when the widget is not placed.
pub fn overview(cx: &App) -> Option<Overview> {
    let feed = cx.try_global::<Feed>()?;
    let settings = feed.settings.as_ref()?;
    let now = unix_now();
    let days = settings.range_days.clamp(7, 90) as usize;
    let today = local_day(now);
    let mut rows = Vec::new();
    for service in settings.enabled_services() {
        let reading = feed.readings.get(&service.id);
        let series = match feed.incidents.get(&service.id) {
            Some((_, incidents)) => statuspage::series(incidents, now, days),
            None => Series::empty(days),
        };
        let name = if !service.name.is_empty() {
            service.name.clone()
        } else {
            reading.map(|r| r.page_name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| service.host().to_string())
        };
        rows.push(Row {
            id: service.id.clone(),
            name,
            logo: logo_of(service),
            official: true,
            host: service.host().to_string(),
            health: reading.map_or(Health::Unknown, |r| r.health),
            incident: reading.and_then(|r| r.incidents.first().cloned()),
            description: reading.map(|r| r.description.clone()).unwrap_or_default(),
            series,
            latency_ms: None,
            link: service.url.clone(),
            known: reading.is_some(),
        });
    }
    for check in settings.urls.iter().filter(|u| u.is_valid()) {
        let reading = feed.readings.get(&check.id);
        let path = zuno_core::net::http::parse_url(&check.url).map(|u| u.target).unwrap_or_default();
        rows.push(Row {
            id: check.id.clone(),
            name: check.label(),
            logo: if path.len() > 1 { Logo::Server } else { Logo::Globe },
            official: false,
            host: check.url.clone(),
            health: reading.map_or(Health::Unknown, |r| r.health),
            incident: None,
            description: reading.map(|r| url_problem(check, r, cx)).unwrap_or_default(),
            series: feed.history.series(&check.id, today, days),
            latency_ms: reading.and_then(|r| r.latency_ms),
            link: check.url.clone(),
            known: reading.is_some(),
        });
    }
    let checked_at = feed.readings.values().map(|r| r.checked_at).max().unwrap_or(0);
    Some(Overview { rows, checked_at, range_days: days as u32 })
}

/// Follows the config: the widget placed, removed or its settings changed.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let settings = config.widget_active(WidgetKind::ServiceStatus).then(|| config.service_status().cloned()).flatten();
    let feed = cx.default_global::<Feed>();
    if feed.settings == settings {
        return;
    }
    let before = feed.settings.take();
    let Some(settings) = settings else {
        // Removed: save the history once, then free everything and stop.
        if feed.history_dirty {
            save(feed.history.clone(), feed.history_path.clone());
        }
        *feed = Feed::default();
        cx.refresh_windows();
        return;
    };
    // What changed is checked again at once; what did not keeps its reading and schedule.
    let ids: HashSet<&str> =
        settings.enabled_services().map(|s| s.id.as_str()).chain(settings.urls.iter().map(|u| u.id.as_str())).collect();
    feed.readings.retain(|id, _| ids.contains(id.as_str()));
    feed.due.retain(|id, _| ids.contains(id.as_str()));
    let url_ids: Vec<&str> = settings.urls.iter().map(|u| u.id.as_str()).collect();
    feed.history.retain(&url_ids);
    if let Some(before) = &before {
        for old in &before.services {
            if settings.services.iter().find(|s| s.id == old.id).is_none_or(|new| new.url != old.url) {
                feed.readings.remove(&old.id);
                feed.incidents.remove(&old.id);
                feed.due.remove(&old.id);
                feed.tracker.forget(&old.id);
            }
        }
        for old in &before.urls {
            if settings.urls.iter().find(|u| u.id == old.id).is_none_or(|new| new != old) {
                feed.readings.remove(&old.id);
                feed.due.remove(&old.id);
                feed.tracker.forget(&old.id);
            }
        }
        if before.check_secs != settings.check_secs || before.range_days != settings.range_days {
            feed.due.retain(|id, _| settings.urls.iter().any(|u| &u.id == id));
        }
    }
    if feed.history_path.is_none() {
        feed.history_path = history::default_path().map(isolated);
        if let Some(path) = &feed.history_path {
            feed.history = history::load(path);
        }
    }
    feed.settings = Some(settings);
    tick(cx);
    cx.refresh_windows();
}

/// An isolated dev instance keeps its own history file.
fn isolated(path: PathBuf) -> PathBuf {
    match std::env::var("ZUNO_ISOLATED") {
        Ok(tag) if !tag.trim().is_empty() => path.with_file_name(format!("service-status.{}.json", tag.trim())),
        _ => path,
    }
}

enum Job {
    Official(Official, bool),
    Url(UrlCheck),
}

/// Starts every check that is due and arms the timer for the next one.
fn tick(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(settings) = feed.settings.clone() else { return };
    let now = Instant::now();
    let mut jobs = Vec::new();
    let unix = unix_now();
    for service in settings.enabled_services() {
        let ready = feed.due.get(&service.id).is_none_or(|due| *due <= now);
        if ready && feed.inflight.insert(service.id.clone()) {
            let stale = feed.incidents.get(&service.id).is_none_or(|(at, _)| unix - at >= INCIDENTS_EVERY);
            jobs.push(Job::Official(service.clone(), stale));
        }
    }
    for check in settings.urls.iter().filter(|u| u.is_valid()) {
        let ready = feed.due.get(&check.id).is_none_or(|due| *due <= now);
        if ready && feed.inflight.insert(check.id.clone()) {
            jobs.push(Job::Url(check.clone()));
        }
    }
    let cache = feed.cache.clone();
    for job in jobs {
        let cache = cache.clone();
        cx.spawn(async move |cx| match job {
            Job::Official(service, stale) => {
                let result = read_official(&service, stale, &cache).await;
                cx.update(|cx| finish_official(&service, result, cx));
            }
            Job::Url(check) => {
                let started = Instant::now();
                let answer = http::fetch(probe::request(&check)).await;
                let reading = probe::judge(&check, &answer, started.elapsed(), unix_now());
                cx.update(|cx| finish_url(&check, reading, cx));
            }
        })
        .detach();
    }
    schedule(cx);
}

struct OfficialRead {
    reading: Reading,
    incidents: Option<Vec<Incident>>,
}

async fn read_official(service: &Official, incidents: bool, cache: &Arc<Mutex<Cache>>) -> Result<OfficialRead, Error> {
    let get = |url: String| Request::get(url).header("User-Agent", "Zuno-Status").timeout(Duration::from_secs(15));
    let summary_url = service.summary_url();
    let request = cache.lock().unwrap_or_else(|e| e.into_inner()).prepare(get(summary_url.clone()));
    let response = http::fetch(request).await?;
    let (response, _) = cache.lock().unwrap_or_else(|e| e.into_inner()).settle(&summary_url, response);
    let reading = response
        .is_success()
        .then(|| statuspage::parse_summary(&response.body, unix_now()))
        .flatten()
        .ok_or(Error::Network(u32::from(response.status)))?;
    let incidents = if incidents {
        match http::fetch(get(service.incidents_url())).await {
            Ok(response) if response.is_success() => statuspage::parse_incidents(&response.body),
            _ => None,
        }
    } else {
        None
    };
    Ok(OfficialRead { reading, incidents })
}

fn finish_official(service: &Official, result: Result<OfficialRead, Error>, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.inflight.remove(&service.id);
    let Some(settings) = feed.settings.clone() else { return };
    let base = Duration::from_secs(u64::from(settings.check_secs.max(30)));
    let alert = match result {
        Ok(read) => {
            feed.failures.remove(&service.id);
            feed.due.insert(service.id.clone(), Instant::now() + base);
            if let Some(incidents) = read.incidents {
                feed.incidents.insert(service.id.clone(), (unix_now(), incidents));
            }
            let health = read.reading.health;
            let detail = read.reading.incidents.first().map(|i| i.name.clone()).unwrap_or_default();
            feed.readings.insert(service.id.clone(), read.reading);
            let name = display_name(feed, service);
            feed.tracker.observe(&service.id, health, 1, Rules::of(&settings), local_minute()).map(|kind| Alert {
                id: service.id.clone(),
                name,
                kind,
                detail,
            })
        }
        Err(_) => {
            // Unreachable: keep the last reading, try again later and later still.
            let failures = feed.failures.entry(service.id.clone()).or_default();
            *failures += 1;
            let wait = backoff::delay(base, *failures, BACKOFF_CAP);
            feed.due.insert(service.id.clone(), Instant::now() + wait);
            None
        }
    };
    after(alert, cx);
}

fn display_name(feed: &Feed, service: &Official) -> String {
    if !service.name.is_empty() {
        return service.name.clone();
    }
    feed.readings
        .get(&service.id)
        .map(|r| r.page_name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| service.host().to_string())
}

fn finish_url(check: &UrlCheck, reading: Reading, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.inflight.remove(&check.id);
    let Some(settings) = feed.settings.clone() else { return };
    feed.due.insert(check.id.clone(), Instant::now() + Duration::from_secs(u64::from(check.interval_secs.max(10))));
    let up = reading.health == Health::Up;
    feed.history.record(&check.id, local_day(reading.checked_at), up, reading.latency_ms.unwrap_or(0));
    feed.history_dirty = true;
    let alert = feed
        .tracker
        .observe(&check.id, reading.health, settings.after_failures, Rules::of(&settings), local_minute())
        .map(|kind| Alert { id: check.id.clone(), name: check.label(), kind, detail: String::new() });
    feed.readings.insert(check.id.clone(), reading);
    if feed.history_dirty && feed.saved_at.is_none_or(|at| at.elapsed() >= SAVE_EVERY) {
        feed.history_dirty = false;
        feed.saved_at = Some(Instant::now());
        save(feed.history.clone(), feed.history_path.clone());
    }
    after(alert, cx);
}

fn after(alert: Option<Alert>, cx: &mut App) {
    if let Some(alert) = alert {
        notify(&alert, cx);
    }
    cx.refresh_windows();
    schedule(cx);
}

fn save(history: History, path: Option<PathBuf>) {
    let Some(path) = path else { return };
    std::thread::spawn(move || {
        if let Err(e) = history::save(&path, &history) {
            eprintln!("service status history not saved: {e}");
        }
    });
}

/// Wakes at the next check that is due; with nothing placed there is no timer.
fn schedule(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.settings.is_none() {
        feed.timer = None;
        return;
    }
    let now = Instant::now();
    let next = feed.due.values().min().copied();
    // Items without a due time are not scheduled yet (a check is running); wake in a minute at the latest.
    let wait =
        next.map_or(Duration::from_secs(60), |due| due.saturating_duration_since(now)).max(Duration::from_secs(1));
    let timer = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(tick);
    });
    cx.default_global::<Feed>().timer = Some(timer);
}

fn notify(alert: &Alert, cx: &mut App) {
    let key = match alert.kind {
        Kind::Down => "down",
        Kind::Degraded => "degraded",
        Kind::Recovered => "recovered",
    };
    let title = t_with(cx, &format!("widgets.serviceStatus.notify.{key}.title"), &[("name", &alert.name)]).to_string();
    let body = if alert.detail.is_empty() {
        t_with(cx, &format!("widgets.serviceStatus.notify.{key}.body"), &[("name", &alert.name)]).to_string()
    } else {
        alert.detail.clone()
    };
    cx.background_spawn(async move {
        if let Err(e) = crate::toast::show(&title, &body) {
            eprintln!("service status alert not shown: {e:?}");
        }
    })
    .detach();
}

/// Why one of the user's URLs counts as down; empty while it is fine.
fn url_problem(check: &UrlCheck, reading: &Reading, cx: &App) -> String {
    if !reading.health.is_problem() {
        return String::new();
    }
    match reading.status_code {
        None | Some(0) => t(cx, "widgets.serviceStatus.noAnswer"),
        Some(code) if code == check.expect_status => t(cx, "widgets.serviceStatus.missingText"),
        Some(code) => t_with(cx, "widgets.serviceStatus.httpStatus", &[("code", &code)]),
    }
    .to_string()
}

/// Quiet hours as the settings dropdown lists them: off, then the presets.
pub fn quiet_options() -> Vec<Option<QuietHours>> {
    std::iter::once(None).chain(QuietHours::PRESETS.into_iter().map(Some)).collect()
}
