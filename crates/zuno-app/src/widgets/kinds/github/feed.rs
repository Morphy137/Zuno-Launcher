//! The data behind every surface of the GitHub widget. Nothing runs until the widget is placed;
//! then one refresh runs at the interval of the settings (longer after errors, and until the reset
//! when the rate limit is spent). The token comes from Windows Credential Manager (pasted in
//! settings) or from the GitHub CLI (`gh auth token`, asked for only when the user chooses it and
//! kept in memory); it is never written anywhere else and never printed.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use zuno_core::{
    github::{
        self,
        api::{self, ApiError},
        model::{CheckState, Extras, Run, Snapshot},
        notify::{self, Event, Kind},
    },
    net::{
        backoff,
        cache::Cache,
        credentials,
        http::{self, Error},
        time::unix_now,
    },
    widgets::{GithubSettings, WidgetKind, github::Auth, quiet::local_minute},
};
use zuno_shell::gpui::{App, AppContext as _, Global, Task};
use zuno_ui::i18n::t_with;

use crate::{state::Store, widgets::live};

/// Seconds between two redraws of the ages while a surface shows them.
const TICK: Duration = Duration::from_secs(60);
/// Unseen, only the notifications need news, and not at once.
const UNSEEN_EVERY: Duration = Duration::from_secs(300);
const BACKOFF_CAP: Duration = Duration::from_secs(900);
/// Repositories and the calendar change slowly.
const EXTRAS_EVERY: i64 = 1800;
/// Repositories whose latest run is looked at.
const RUN_REPOS: usize = 3;

/// Everything one refresh gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub snapshot: Snapshot,
    pub extras: Extras,
    pub run: Option<Run>,
}

/// Why the last refresh did not give data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No token yet.
    NoToken,
    /// The token was refused (wrong, expired or revoked).
    Unauthorized,
    /// The token lacks a permission the queries need.
    Forbidden,
    /// The rate limit is spent; wait for the reset.
    Limited,
    Offline,
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Token,
    Cli,
}

/// What the account card says about a sign-in in progress.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignIn {
    pub busy: bool,
    /// i18n key of what went wrong.
    pub error: Option<&'static str>,
}

#[derive(Default)]
struct Feed {
    /// A surface shows the widget.
    visible: bool,
    /// Unix seconds of the last try, of the last answer with everything the surfaces draw, and
    /// until when GitHub asked not to come back.
    tried: i64,
    complete: i64,
    hold: i64,
    tick: Option<Task<()>>,
    settings: Option<GithubSettings>,
    token: Option<Arc<str>>,
    via: Option<Via>,
    login: Option<String>,
    data: Option<Arc<Data>>,
    problem: Option<Problem>,
    errors: u32,
    fetching: bool,
    cache: Arc<Mutex<Cache>>,
    sign_in: SignIn,
    timer: Option<Task<()>>,
}

impl Global for Feed {}

/// Debug builds only: `ZUNO_GITHUB_FIXTURE=1` shows recorded answers instead of the network, for
/// screenshots without an account.
#[cfg(debug_assertions)]
fn fixture() -> bool {
    std::env::var_os("ZUNO_GITHUB_FIXTURE").is_some()
}

#[cfg(not(debug_assertions))]
fn fixture() -> bool {
    false
}

/// Why `data` is old, while there is some and the last refresh failed.
pub fn stale(cx: &App) -> Option<(Problem, i64)> {
    let fetched = data(cx)?.snapshot.fetched;
    Some((problem(cx)?, fetched))
}

/// A refresh is on its way.
pub fn busy(cx: &App) -> bool {
    cx.try_global::<Feed>().is_some_and(|f| f.fetching)
}

pub fn data(cx: &App) -> Option<Arc<Data>> {
    cx.try_global::<Feed>()?.data.clone()
}

pub fn problem(cx: &App) -> Option<Problem> {
    let feed = cx.try_global::<Feed>()?;
    feed.problem.clone().or_else(|| (feed.token.is_none() && !fixture()).then_some(Problem::NoToken))
}

/// The signed-in account (login and where the token came from).
pub fn account(cx: &App) -> Option<(String, Via)> {
    let feed = cx.try_global::<Feed>()?;
    if fixture() {
        return Some(("octo-dev".into(), Via::Cli));
    }
    feed.token.as_ref()?;
    Some((feed.login.clone()?, feed.via?))
}

pub fn sign_in_state(cx: &App) -> SignIn {
    cx.try_global::<Feed>().map(|f| f.sign_in.clone()).unwrap_or_default()
}

/// Whether the GitHub CLI is on the PATH (a file check, nothing is run).
pub fn cli_available() -> bool {
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        std::env::var_os("PATH")
            .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join("gh.exe").is_file()))
    })
}

/// The settings fields a refresh depends on: a change in one of them fetches again.
fn query_of(settings: &GithubSettings) -> GithubSettings {
    let blank = GithubSettings::default();
    GithubSettings {
        auth: settings.auth,
        direct_only: settings.direct_only,
        review_drafts: settings.review_drafts,
        mine_drafts: settings.mine_drafts,
        repos: settings.repos.clone(),
        also_contributed: settings.also_contributed,
        workflow: settings.workflow.clone(),
        only_my_branches: settings.only_my_branches,
        show_run: settings.show_run,
        ..blank
    }
}

/// Follows the config: the widget placed, removed or its settings changed.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let settings = config.widget_active(WidgetKind::Github).then(|| config.github().cloned()).flatten();
    let feed = cx.default_global::<Feed>();
    if feed.settings == settings {
        return;
    }
    let Some(new) = settings else {
        // Removed: forget everything (the stored token stays in Credential Manager until sign out).
        *feed = Feed { visible: feed.visible, ..Feed::default() };
        live::changed(WidgetKind::Github, cx);
        return;
    };
    let before = feed.settings.replace(new.clone());
    let first = before.is_none();
    let refetch = first || before.as_ref().is_some_and(|b| query_of(b) != query_of(&new));
    if first || before.as_ref().is_some_and(|b| b.auth != new.auth) {
        feed.token = None;
        feed.via = None;
        feed.login = None;
        feed.problem = None;
        resolve_token(&new, cx);
    }
    if refetch {
        refresh(true, cx);
    } else {
        schedule(cx);
        live::changed(WidgetKind::Github, cx);
    }
}

/// Loads the token the settings point to: Credential Manager, or the GitHub CLI (asked once).
fn resolve_token(settings: &GithubSettings, cx: &mut App) {
    match settings.auth {
        Auth::Token => {
            if let Some((login, token)) = credentials::read(&credentials::target(github::CREDENTIAL)) {
                let feed = cx.default_global::<Feed>();
                feed.token = Some(token.into());
                feed.via = Some(Via::Token);
                feed.login = Some(login);
                feed.problem = None;
            }
        }
        Auth::Cli => {
            if cli_available() {
                use_cli_token(cx);
            } else {
                cx.default_global::<Feed>().sign_in.error = Some("widgets.github.settings.noCli");
            }
        }
    }
}

/// Asks the GitHub CLI for its token (`gh auth token`) on a worker thread and checks it.
fn use_cli_token(cx: &mut App) {
    cx.default_global::<Feed>().sign_in = SignIn { busy: true, error: None };
    cx.spawn(async move |cx| {
        let outcome = cx
            .background_spawn(async move {
                let token = cli_token().ok_or("widgets.github.settings.noCliLogin")?;
                let login = http::send(&api::user_request(&token))
                    .map_err(|_| "widgets.github.settings.offline")
                    .and_then(|r| api::parse_user(&r).map_err(|_| "widgets.github.settings.rejected"))?;
                Ok::<_, &'static str>((token, login))
            })
            .await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            feed.sign_in = SignIn::default();
            match outcome {
                Ok((token, login)) => {
                    feed.token = Some(token.into());
                    feed.via = Some(Via::Cli);
                    feed.login = Some(login);
                    feed.problem = None;
                    refresh(true, cx);
                }
                Err(key) => feed.sign_in.error = Some(key),
            }
            live::changed(WidgetKind::Github, cx);
        });
    })
    .detach();
}

/// `gh auth token`, without a console window. `None` when `gh` is missing or not logged in.
fn cli_token() -> Option<String> {
    use std::{os::windows::process::CommandExt as _, process::Command};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new("gh").args(["auth", "token"]).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    let token = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && !token.is_empty()).then_some(token)
}

/// Checks a pasted token against `/user` and keeps it in Credential Manager.
pub fn sign_in(token: String, cx: &mut App) {
    let token = token.trim().to_string();
    if token.is_empty() {
        return;
    }
    cx.default_global::<Feed>().sign_in = SignIn { busy: true, error: None };
    live::changed(WidgetKind::Github, cx);
    cx.spawn(async move |cx| {
        let outcome = cx
            .background_spawn(async move {
                let login = http::send(&api::user_request(&token))
                    .map_err(|_| "widgets.github.settings.offline")
                    .and_then(|r| api::parse_user(&r).map_err(|_| "widgets.github.settings.rejected"))?;
                credentials::write(&credentials::target(github::CREDENTIAL), &login, &token)
                    .map_err(|_| "widgets.github.settings.notSaved")?;
                Ok::<_, &'static str>((token, login))
            })
            .await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            feed.sign_in = SignIn::default();
            match outcome {
                Ok((token, login)) => {
                    feed.token = Some(token.into());
                    feed.via = Some(Via::Token);
                    feed.login = Some(login);
                    feed.problem = None;
                    feed.errors = 0;
                    refresh(true, cx);
                }
                Err(key) => feed.sign_in.error = Some(key),
            }
            live::changed(WidgetKind::Github, cx);
        });
    })
    .detach();
}

/// The "Use my GitHub CLI login" button: switch to the CLI and read its token now.
pub fn use_cli(cx: &mut App) {
    crate::hub::edit(cx, |c| c.edit_github(|s| s.auth = Auth::Cli));
    // `sync` ran with the new setting; when the token was already resolved it stays.
    if cx.default_global::<Feed>().via != Some(Via::Cli) {
        use_cli_token(cx);
    }
}

/// Removes the stored token (and the CLI one from memory) and the data it fetched.
pub fn sign_out(cx: &mut App) {
    credentials::delete(&credentials::target(github::CREDENTIAL));
    let feed = cx.default_global::<Feed>();
    *feed = Feed { visible: feed.visible, settings: feed.settings.take(), ..Feed::default() };
    crate::hub::edit(cx, |c| c.edit_github(|s| s.auth = Auth::Token));
    live::changed(WidgetKind::Github, cx);
}

/// A refresh now (the interval restarts after it).
pub fn refresh_now(cx: &mut App) {
    refresh(true, cx);
}

/// The first surface showing the widget appeared, or the last one went.
pub fn shown_changed(shown: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.visible = shown;
    let now = unix_now();
    // Someone looks at a failure of a while ago: the network may be back.
    if shown && feed.errors > 0 && now >= feed.hold && now - feed.tried >= TICK.as_secs() as i64 {
        refresh(true, cx);
    } else {
        schedule(cx);
    }
    keep_ages(cx);
}

/// Redraws the ages once a minute, only while they are on screen.
fn keep_ages(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if !feed.visible || feed.data.is_none() {
        feed.tick = None;
        return;
    }
    if feed.tick.is_some() {
        return;
    }
    let tick = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            cx.update(|cx| live::changed(WidgetKind::Github, cx));
        }
    });
    cx.default_global::<Feed>().tick = Some(tick);
}

// ---- Fetching -----------------------------------------------------------------------------------------

enum Failure {
    Api(ApiError),
    Net,
    /// The server said when to come back.
    Wait(Duration),
}

struct Fetched {
    /// Asked for everything, not only for what the notifications compare.
    complete: bool,
    snapshot: Snapshot,
    extras: Option<Extras>,
    run: Option<Run>,
}

/// Repositories whose workflow runs are looked at: the ones switched on, else the user's own
/// most recently pushed, else those of the pull requests.
fn run_repos(settings: &GithubSettings, extras: Option<&Extras>, snapshot: &Snapshot) -> Vec<String> {
    let mut repos: Vec<String> = settings.repos.iter().filter(|r| r.enabled).map(|r| r.name.clone()).collect();
    if repos.is_empty() {
        repos = extras
            .map(|e| e.repos.iter().filter(|r| !r.contributed).map(|r| r.name.clone()).collect())
            .unwrap_or_default();
    }
    if repos.is_empty() {
        for pr in &snapshot.mine {
            if !repos.contains(&pr.repo) {
                repos.push(pr.repo.clone());
            }
        }
    }
    repos.truncate(RUN_REPOS);
    repos
}

/// One revalidated GET: the kept body when nothing changed.
fn cached(cache: &Mutex<Cache>, request: http::Request) -> Result<http::Response, Error> {
    let url = request.url.clone();
    let prepared = cache.lock().unwrap_or_else(|e| e.into_inner()).prepare(request);
    let response = http::send(&prepared)?;
    Ok(cache.lock().unwrap_or_else(|e| e.into_inner()).settle(&url, response).0)
}

fn fetch_all(
    token: &str,
    settings: &GithubSettings,
    cache: &Mutex<Cache>,
    previous: Option<&Extras>,
    complete: bool,
    now: i64,
) -> Result<Fetched, Failure> {
    let response = http::send(&api::pulls_request(token, settings)).map_err(|_| Failure::Net)?;
    if let Some(wait) = backoff::rate_limited(&response, now) {
        return Err(Failure::Wait(wait));
    }
    let snapshot = api::parse_pulls(&response, settings, now).map_err(Failure::Api)?;
    if !complete {
        return Ok(Fetched { complete, snapshot, extras: None, run: None });
    }

    // The repositories and the calendar: every half hour, and a failure keeps the old ones.
    let stale = previous.is_none_or(|e| now - e.fetched >= EXTRAS_EVERY);
    let extras = stale
        .then(|| http::send(&api::slow_request(token, now)).ok().and_then(|r| api::parse_slow(&r, now).ok()))
        .flatten();

    let run = if settings.show_run {
        let repos = run_repos(settings, extras.as_ref().or(previous), &snapshot);
        let mut best: Option<(String, api::RunHead)> = None;
        for repo in repos {
            let Ok(response) = cached(cache, api::runs_request(token, &repo, settings, &snapshot.login)) else {
                continue;
            };
            let Ok(heads) = api::parse_runs(&response.body) else { continue };
            if let Some(head) = api::latest_run(&heads, &settings.workflow)
                && best.as_ref().is_none_or(|(_, b)| head.created > b.created)
            {
                best = Some((repo, head.clone()));
            }
        }
        best.map(|(repo, head)| {
            let jobs = cached(cache, api::jobs_request(token, &repo, head.id))
                .ok()
                .and_then(|r| api::parse_jobs(&r.body).ok())
                .unwrap_or_default();
            api::assemble_run(&repo, &head, jobs)
        })
    } else {
        None
    };
    Ok(Fetched { complete, snapshot, extras, run })
}

/// The fixture's answer. `ZUNO_GITHUB_FIXTURE` may name a file whose text says what happens next:
/// `offline`, `rejected`, `forbidden`, `limited` or `later` (the data moves on).
#[cfg(debug_assertions)]
fn recorded(settings: &GithubSettings) -> Result<Fetched, Failure> {
    let script = std::env::var_os("ZUNO_GITHUB_FIXTURE").and_then(|path| std::fs::read_to_string(path).ok());
    let now = unix_now();
    let (snapshot, extras, run) = match script.as_deref().map(str::trim) {
        Some("offline") => return Err(Failure::Net),
        Some("rejected") => return Err(Failure::Api(ApiError::Unauthorized)),
        Some("forbidden") => return Err(Failure::Api(ApiError::Forbidden)),
        Some("limited") => return Err(Failure::Wait(Duration::from_secs(900))),
        Some("later") => github::fixtures::load_later(now, settings),
        _ => github::fixtures::load(now, settings),
    };
    Ok(Fetched { complete: true, snapshot, extras: Some(extras), run })
}

/// Asks GitHub now: for everything the surfaces draw, or (`complete` off) only for the pull
/// requests the notifications compare.
fn refresh(complete: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(settings) = feed.settings.clone() else { return };
    if feed.fetching {
        return;
    }
    feed.timer = None;
    #[cfg(debug_assertions)]
    if fixture() {
        // Slow enough to see it work, except at the start.
        let wait = Duration::from_millis(if feed.data.is_some() { 1400 } else { 0 });
        feed.fetching = true;
        live::changed(WidgetKind::Github, cx);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            let result = recorded(&settings);
            cx.update(|cx| finish(result, cx));
        })
        .detach();
        return;
    }
    let Some(token) = feed.token.clone() else {
        // A refused token was let go: say so until there is another.
        feed.problem.get_or_insert(Problem::NoToken);
        live::changed(WidgetKind::Github, cx);
        return;
    };
    feed.fetching = true;
    let cache = feed.cache.clone();
    let previous = feed.data.as_ref().map(|d| d.extras.clone());
    live::changed(WidgetKind::Github, cx);
    cx.spawn(async move |cx| {
        let result = cx
            .background_spawn(async move {
                let previous = previous.as_ref().filter(|e| e.fetched > 0);
                fetch_all(&token, &settings, &cache, previous, complete, unix_now())
            })
            .await;
        cx.update(|cx| finish(result, cx));
    })
    .detach();
}

fn finish(result: Result<Fetched, Failure>, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.fetching = false;
    let Some(settings) = feed.settings.clone() else { return };
    let now = unix_now();
    feed.tried = now;
    feed.hold = 0;
    match result {
        Ok(fetched) => {
            feed.errors = 0;
            feed.problem = None;
            let before = feed.data.take();
            let events = match (&before, settings.any_notification()) {
                (Some(before), true) => notify::events(&before.snapshot, &fetched.snapshot, &settings, local_minute()),
                _ => Vec::new(),
            };
            let (mut extras, mut run) = (fetched.extras, fetched.run);
            if let Some(before) = &before {
                extras = extras.or_else(|| Some(before.extras.clone()));
                if !fetched.complete {
                    run = before.run.clone();
                }
            }
            if fetched.complete {
                feed.complete = now;
            }
            feed.login = Some(fetched.snapshot.login.clone()).filter(|l| !l.is_empty()).or(feed.login.take());
            feed.data = Some(Arc::new(Data { snapshot: fetched.snapshot, extras: extras.unwrap_or_default(), run }));
            for event in &events {
                toast(event, cx);
            }
        }
        Err(failure) => {
            feed.errors += 1;
            feed.problem = Some(match failure {
                Failure::Api(ApiError::Unauthorized) => {
                    // A refused token is useless: nothing more is asked until the user signs in again.
                    feed.token = None;
                    Problem::Unauthorized
                }
                Failure::Api(ApiError::Forbidden) => Problem::Forbidden,
                Failure::Api(ApiError::RateLimited) => Problem::Limited,
                Failure::Wait(wait) => {
                    feed.hold = now + wait.as_secs().min(3600) as i64;
                    Problem::Limited
                }
                Failure::Api(other) => Problem::Other(other.to_string()),
                Failure::Net => Problem::Offline,
            });
        }
    }
    live::changed(WidgetKind::Github, cx);
    schedule(cx);
    keep_ages(cx);
}

/// How often GitHub is asked: as the settings say while a surface shows the widget, less often for
/// the notifications alone, and never when nobody would hear.
fn pace(settings: &GithubSettings, visible: bool) -> Option<Duration> {
    let every = Duration::from_secs(u64::from(settings.refresh_secs.clamp(60, 3600)));
    if visible { Some(every) } else { settings.any_notification().then(|| every.max(UNSEEN_EVERY)) }
}

impl Feed {
    /// Seconds until the next refresh; `None` when none is due.
    fn due_in(&self, now: i64) -> Option<i64> {
        let every = pace(self.settings.as_ref()?, self.visible)?;
        let next = if self.errors > 0 {
            self.tried + backoff::delay(every, self.errors, BACKOFF_CAP).as_secs() as i64
        } else {
            // What the notifications asked for while unseen does not fill a surface.
            (if self.visible { self.complete } else { self.tried }) + every.as_secs() as i64
        };
        Some((next.max(self.hold) - now).max(0))
    }
}

/// Sets the next refresh, now when it is overdue.
fn schedule(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.fetching {
        return;
    }
    feed.timer = None;
    if feed.token.is_none() && !fixture() {
        return;
    }
    let complete = feed.visible;
    match feed.due_in(unix_now()) {
        None => {}
        Some(0) => refresh(complete, cx),
        Some(wait) => {
            let timer = cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(wait as u64)).await;
                cx.update(|cx| refresh(complete, cx));
            });
            cx.default_global::<Feed>().timer = Some(timer);
        }
    }
}

// ---- Re-run ---------------------------------------------------------------------------------------------

/// What to re-run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The latest run shown by the widget.
    Latest,
    /// The newest failed run of a pull request's branch.
    Branch { repo: String, branch: String },
}

/// Re-runs the failed jobs. The token needs the Actions write permission.
pub fn rerun(target: Target, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(token) = feed.token.clone() else { return };
    let latest = feed.data.as_ref().and_then(|d| d.run.clone());
    cx.spawn(async move |cx| {
        let outcome = cx
            .background_spawn(async move {
                let (repo, id) = match target {
                    Target::Latest => {
                        let run = latest.filter(|r| r.state == CheckState::Failed).ok_or(Rerun::Nothing)?;
                        (run.repo, run.id)
                    }
                    Target::Branch { repo, branch } => {
                        let response = http::send(&api::branch_runs_request(&token, &repo, &branch))
                            .map_err(|_| Rerun::Offline)?;
                        api::check(&response).map_err(Rerun::from_api)?;
                        let heads = api::parse_runs(&response.body).map_err(|_| Rerun::Nothing)?;
                        let failed = heads.into_iter().find(|h| h.state == CheckState::Failed).ok_or(Rerun::Nothing)?;
                        (repo, failed.id)
                    }
                };
                let response = http::send(&api::rerun_request(&token, &repo, id)).map_err(|_| Rerun::Offline)?;
                api::rerun_accepted(&response).map_err(Rerun::from_api)
            })
            .await;
        cx.update(|cx| {
            let (title, body) = match &outcome {
                Ok(()) => ("widgets.github.rerun.started", "widgets.github.rerun.startedBody"),
                Err(Rerun::Forbidden) => ("widgets.github.rerun.denied", "widgets.github.rerun.deniedBody"),
                Err(_) => ("widgets.github.rerun.failed", "widgets.github.rerun.failedBody"),
            };
            let (title, body) = (t_with(cx, title, &[]).to_string(), t_with(cx, body, &[]).to_string());
            cx.background_spawn(async move {
                let _ = crate::toast::show(&title, &body);
            })
            .detach();
            if outcome.is_ok() {
                // GitHub needs a moment to queue the run before it shows as running.
                let timer = cx.spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    cx.update(|cx| refresh(true, cx));
                });
                cx.default_global::<Feed>().timer = Some(timer);
            }
        });
    })
    .detach();
}

enum Rerun {
    Nothing,
    Offline,
    Forbidden,
    Other,
}

impl Rerun {
    fn from_api(error: ApiError) -> Self {
        match error {
            ApiError::Forbidden => Rerun::Forbidden,
            _ => Rerun::Other,
        }
    }
}

// ---- Notifications ------------------------------------------------------------------------------------

fn toast(event: &Event, cx: &mut App) {
    let key = match event.kind {
        Kind::CiFailed => "ciFailed",
        Kind::ReviewRequested => "review",
        Kind::ChangesRequested => "changes",
        Kind::Approved => "approved",
        Kind::Merged => "merged",
    };
    let params: [(&str, &dyn std::fmt::Display); 4] =
        [("number", &event.number), ("title", &event.title), ("repo", &event.repo), ("who", &event.who)];
    let title = t_with(cx, &format!("widgets.github.notify.{key}.title"), &params).to_string();
    let body = t_with(cx, &format!("widgets.github.notify.{key}.body"), &params).to_string();
    cx.background_spawn(async move {
        if let Err(e) = crate::toast::show(&title, &body) {
            eprintln!("github notification not shown: {e:?}");
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silent() -> GithubSettings {
        GithubSettings {
            notify_ci_fails: false,
            notify_review_requested: false,
            notify_changes_requested: false,
            notify_approved: false,
            notify_merged: false,
            ..GithubSettings::default()
        }
    }

    #[test]
    fn unseen_it_asks_only_for_the_notifications() {
        let every = |settings: &GithubSettings, visible| pace(settings, visible).map(|d| d.as_secs());
        let loud = GithubSettings::default();
        assert_eq!((every(&loud, true), every(&loud, false)), (Some(120), Some(300)));
        let slow = GithubSettings { refresh_secs: 900, ..loud };
        assert_eq!(every(&slow, false), Some(900));
        assert_eq!((every(&silent(), true), every(&silent(), false)), (Some(120), None));
    }

    #[test]
    fn a_surface_that_appears_refreshes_only_old_data() {
        let mut feed =
            Feed { settings: Some(GithubSettings::default()), tried: 1000, complete: 1000, ..Feed::default() };
        assert_eq!(feed.due_in(1060), Some(240), "unseen: the notifications' pace");
        feed.visible = true;
        assert_eq!(feed.due_in(1060), Some(60));
        assert_eq!(feed.due_in(1500), Some(0), "old: now");
        // Asked for the notifications a moment ago, but the run on screen is old.
        feed.tried = 1490;
        assert_eq!(feed.due_in(1500), Some(0));
        // GitHub said when to come back.
        (feed.errors, feed.hold) = (1, 2400);
        assert_eq!(feed.due_in(1500), Some(900));
    }
}
