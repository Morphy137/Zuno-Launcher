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
        *feed = Feed::default();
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
        resolve_token(&new, cx);
    }
    if refetch {
        refresh(cx);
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
                    refresh(cx);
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
                    refresh(cx);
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
    let settings = feed.settings.take();
    *feed = Feed::default();
    feed.settings = settings;
    crate::hub::edit(cx, |c| c.edit_github(|s| s.auth = Auth::Token));
    live::changed(WidgetKind::Github, cx);
}

/// A refresh now (the interval restarts after it).
pub fn refresh_now(cx: &mut App) {
    refresh(cx);
}

// ---- Fetching -----------------------------------------------------------------------------------------

enum Failure {
    Api(ApiError),
    Net,
    /// The server said when to come back.
    Wait(Duration),
}

struct Fetched {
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
    now: i64,
) -> Result<Fetched, Failure> {
    let response = http::send(&api::pulls_request(token, settings)).map_err(|_| Failure::Net)?;
    if let Some(wait) = backoff::rate_limited(&response, now) {
        return Err(Failure::Wait(wait));
    }
    let snapshot = api::parse_pulls(&response, settings, now).map_err(Failure::Api)?;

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
    Ok(Fetched { snapshot, extras, run })
}

fn refresh(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(settings) = feed.settings.clone() else { return };
    if feed.fetching {
        return;
    }
    feed.timer = None;
    #[cfg(debug_assertions)]
    if fixture() {
        let now = unix_now();
        let (snapshot, extras, run) = github::fixtures::load(now, &settings);
        feed.problem = None;
        feed.data = Some(Arc::new(Data { snapshot, extras, run }));
        live::changed(WidgetKind::Github, cx);
        return;
    }
    let Some(token) = feed.token.clone() else {
        feed.problem = Some(Problem::NoToken);
        live::changed(WidgetKind::Github, cx);
        return;
    };
    feed.fetching = true;
    let cache = feed.cache.clone();
    let previous = feed.data.as_ref().map(|d| d.extras.clone());
    cx.spawn(async move |cx| {
        let result = cx
            .background_spawn(async move {
                let now = unix_now();
                fetch_all(&token, &settings, &cache, previous.as_ref().filter(|e| e.fetched > 0), now)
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
    let base = Duration::from_secs(u64::from(settings.refresh_secs.clamp(60, 3600)));
    let wait = match result {
        Ok(fetched) => {
            feed.errors = 0;
            feed.problem = None;
            let before = feed.data.take();
            let extras = fetched.extras.or_else(|| before.as_ref().map(|d| d.extras.clone())).unwrap_or_default();
            let events = match (&before, settings.any_notification()) {
                (Some(before), true) => notify::events(&before.snapshot, &fetched.snapshot, &settings, local_minute()),
                _ => Vec::new(),
            };
            feed.login = Some(fetched.snapshot.login.clone()).filter(|l| !l.is_empty()).or(feed.login.take());
            feed.data = Some(Arc::new(Data { snapshot: fetched.snapshot, extras, run: fetched.run }));
            for event in &events {
                toast(event, cx);
            }
            base
        }
        Err(failure) => {
            feed.errors += 1;
            let step = backoff::delay(base, feed.errors, BACKOFF_CAP);
            match failure {
                Failure::Api(ApiError::Unauthorized) => {
                    // A refused token is useless: stop until the user signs in again.
                    feed.problem = Some(Problem::Unauthorized);
                    feed.token = None;
                    live::changed(WidgetKind::Github, cx);
                    return;
                }
                Failure::Api(ApiError::Forbidden) => {
                    feed.problem = Some(Problem::Forbidden);
                    step
                }
                Failure::Api(ApiError::RateLimited) => {
                    feed.problem = Some(Problem::Limited);
                    step
                }
                Failure::Wait(wait) => {
                    feed.problem = Some(Problem::Limited);
                    wait.min(Duration::from_secs(3600))
                }
                Failure::Api(other) => {
                    feed.problem = Some(Problem::Other(other.to_string()));
                    step
                }
                Failure::Net => {
                    feed.problem = Some(Problem::Offline);
                    step
                }
            }
        }
    };
    live::changed(WidgetKind::Github, cx);
    arm(wait, cx);
}

fn schedule(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(settings) = &feed.settings else { return };
    if feed.fetching || feed.token.is_none() && !fixture() {
        return;
    }
    let base = Duration::from_secs(u64::from(settings.refresh_secs.clamp(60, 3600)));
    arm(backoff::delay(base, feed.errors, BACKOFF_CAP), cx);
}

fn arm(wait: Duration, cx: &mut App) {
    let timer = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(refresh);
    });
    cx.default_global::<Feed>().timer = Some(timer);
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
                    cx.update(refresh);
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
