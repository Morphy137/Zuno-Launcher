//! The live state behind every surface: sessions, requests waiting in the widget and the pipe the
//! hook helper talks to. Everything starts when the widget is placed and stops when it is removed
//! (no pipe, no watch, no timer). What an agent writes on disk is read as soon as Windows tells of it
//! ([`watch`]), so the end of a turn is news at once. Everything is read too, and the agents that
//! went away looked for, every [`SHOWING`] while a surface shows the widget, every [`HIDDEN`]
//! otherwise.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use zuno_core::{
    agents::{
        Agent, antigravity, claude, codex, native, opencode, pipe, process,
        protocol::{Decision, Envelope, EventKind, HookEvent, Reply},
        questions::Questions,
        rules::{self, Verdict},
        sessions::{Change, Recent, Session, Sessions, State, Watched},
        unix_now,
    },
    widgets::{
        WidgetKind,
        agents::{AgentsSettings, Requests, Then},
    },
};
use zuno_shell::gpui::{App, AppContext as _, Global, Task};
use zuno_ui::i18n::{t, t_with};

use crate::{
    state::Store,
    watch::trees::{Pace, Source, Sources, Watch},
    widgets::live,
};

const SHOWING: Duration = Duration::from_secs(4);
const HIDDEN: Duration = Duration::from_secs(30);
/// A burst of writes is read once it stops, or while it goes on.
const PACE: Pace = Pace { quiet: Duration::from_millis(35), max_wait: Duration::from_millis(150) };
/// Shortest wait between two reads; a slow one waits [`REST_TIMES`] what it took, so that following
/// an agent at work stays a small part of one core.
const REST: Duration = Duration::from_millis(100);
const REST_MAX: Duration = Duration::from_millis(400);
const REST_TIMES: u32 = 30;
/// How often OpenCode's database is looked at while OpenCode runs: it keeps the journal open, and
/// Windows does not tell of those writes.
const PULSE: Duration = Duration::from_secs(1);
/// Waits between attempts to open a pipe another Zuno serves; the last one repeats.
const RETRY: [u64; 4] = [5, 15, 30, 60];

struct Incoming {
    line: String,
    responder: pipe::Responder,
}

struct Pending {
    questions: Option<Questions>,
    responder: pipe::Responder,
    _timeout: Task<()>,
}

/// What reads the agents' files, kept between reads.
#[derive(Default)]
struct Readers {
    antigravity: antigravity::Reader,
    claude: claude::Reader,
    codex: codex::Reader,
    opencode: opencode::Reader,
}

/// The agents whose files are read.
const READ: [Agent; 4] = [Agent::Claude, Agent::Codex, Agent::Antigravity, Agent::OpenCode];

impl Readers {
    fn read(&mut self, agent: Agent, known: &[Session], now: i64) -> Option<Sessions> {
        match agent {
            Agent::Claude => Some(self.claude.read(&claude::root()?, known, now)),
            Agent::Codex => Some(self.codex.read(&codex::sessions_root()?, now)),
            Agent::Antigravity => Some(self.antigravity.read(&zuno_core::antigravity::root()?, now)),
            Agent::OpenCode => Some(self.opencode.read(&opencode::database()?, now)),
            Agent::Gemini => None,
        }
    }
}

#[derive(Default)]
struct Feed {
    settings: Option<AgentsSettings>,
    sessions: Sessions,
    recent: Recent,
    visible: bool,
    dock_enabled: bool,
    server: Option<pipe::Server>,
    /// Why the pipe could not be opened (another Zuno serves it).
    pipe_error: bool,
    listener: Option<Task<()>>,
    retries: usize,
    retry: Option<Task<()>>,
    pending: HashMap<u64, Pending>,
    readers: Option<Arc<Mutex<Readers>>>,
    /// When each agent's files were last read: what ended before is old news.
    read_at: HashMap<Agent, i64>,
    unavailable: BTreeSet<Agent>,
    scan_timer: Option<Task<()>>,
    /// A read is going on, or the wait after it.
    scanning: bool,
    /// The agents to read after that.
    queued: BTreeSet<Agent>,
    /// What tells that an agent wrote something.
    watches: HashMap<Agent, Watch>,
    writes: Option<(async_channel::Sender<Agent>, Task<()>)>,
    /// A missed write must not leave a running turn waiting for the hidden widget's timer.
    follow_up: HashMap<Agent, (Task<()>, bool)>,
    /// A directory changed, possibly outside the cached set of logs.
    discover: BTreeSet<Agent>,
    /// Looks at OpenCode's database while it runs.
    pulse: Option<Task<()>>,
    expiry: Option<Task<()>>,
    /// Redraws when a time on screen changes.
    clock: Option<Task<()>>,
}

impl Global for Feed {}

pub fn unavailable(agent: Agent, cx: &App) -> bool {
    cx.try_global::<Feed>().is_some_and(|feed| feed.unavailable.contains(&agent))
}

pub fn enabled(cx: &App) -> Vec<Agent> {
    let Some(settings) = cx.try_global::<Feed>().and_then(|feed| feed.settings.as_ref()) else { return Vec::new() };
    READ.into_iter().filter(|&agent| agent_on(settings, agent)).collect()
}

/// The sessions as they are now.
pub fn sessions(cx: &App) -> Option<&Sessions> {
    let feed = cx.try_global::<Feed>()?;
    feed.settings.as_ref().map(|_| &feed.sessions)
}

/// The last sessions that ended, for when there is none to show.
pub fn recent(cx: &App) -> Vec<Session> {
    let Some(feed) = cx.try_global::<Feed>().filter(|f| f.settings.is_some()) else { return Vec::new() };
    feed.recent.besides(&feed.sessions).cloned().collect()
}

/// The pipe could not be opened: hooks cannot reach this Zuno.
pub fn pipe_failed(cx: &App) -> bool {
    cx.try_global::<Feed>().is_some_and(|f| f.pipe_error)
}

/// The first surface showing the widget appeared, or the last one went.
pub fn shown_changed(shown: bool, cx: &mut App) {
    cx.default_global::<Feed>().visible = shown;
    if shown {
        scan(READ.into(), cx);
    }
    tick(cx);
}

/// Follows the config: the widget placed, removed or its settings changed.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let settings = config.widget_active(WidgetKind::Agents).then(|| config.agents().cloned()).flatten();
    let dock_enabled = super::dock::enabled(cx);
    let feed = cx.default_global::<Feed>();
    if feed.settings == settings && feed.dock_enabled == dock_enabled {
        return;
    }
    let keep_changed = feed.settings.as_ref().map(|s| s.keep_minutes) != settings.as_ref().map(|s| s.keep_minutes);
    feed.dock_enabled = dock_enabled;
    feed.settings = settings;
    let Some(settings) = feed.settings.clone() else {
        // Removed: stop listening; waiting requests fall back to the agents' own prompts.
        let feed = std::mem::take(cx.default_global::<Feed>());
        for (_, pending) in feed.pending {
            pending.responder.send(&Reply::pass().line());
        }
        live::changed(WidgetKind::Agents, cx);
        return;
    };
    if feed.server.is_none() && feed.retry.is_none() {
        listen(cx);
    }
    let feed = cx.default_global::<Feed>();
    for agent in READ.into_iter().chain([Agent::Gemini]) {
        if !agent_on(&settings, agent) {
            feed.sessions.remove_agent(agent);
            feed.recent.remove_agent(agent);
            feed.read_at.remove(&agent);
            feed.unavailable.remove(&agent);
        }
    }
    release_abandoned(feed);
    feed.pending.retain(|id, pending| {
        if settings.requests == Requests::Terminal || (!dock_enabled && pending.questions.is_some()) {
            feed.sessions.resolve(*id, unix_now());
            return false;
        }
        true
    });
    if feed.readers.is_none() {
        feed.readers = Some(Default::default());
    }
    watch(&settings, cx);
    scan(READ.into(), cx);
    if keep_changed {
        expire(cx);
    }
    live::changed(WidgetKind::Agents, cx);
}

fn listen(cx: &mut App) {
    let (tx, rx) = async_channel::unbounded::<Incoming>();
    let name = pipe::name(pipe::isolated_tag().as_deref());
    let server = pipe::serve(&name, move |line, responder| {
        let _ = tx.send_blocking(Incoming { line, responder });
    });
    let feed = cx.default_global::<Feed>();
    match server {
        Ok(server) => {
            feed.server = Some(server);
            (feed.retries, feed.retry) = (0, None);
            if std::mem::take(&mut feed.pipe_error) {
                live::changed(WidgetKind::Agents, cx);
            }
        }
        Err(e) => {
            if !std::mem::replace(&mut feed.pipe_error, true) {
                eprintln!("agents: pipe {name} not opened: {e}");
                live::changed(WidgetKind::Agents, cx);
            }
            let feed = cx.default_global::<Feed>();
            let wait = Duration::from_secs(RETRY[feed.retries.min(RETRY.len() - 1)]);
            feed.retries += 1;
            let retry = cx.spawn(async move |cx| {
                cx.background_executor().timer(wait).await;
                cx.update(listen);
            });
            cx.default_global::<Feed>().retry = Some(retry);
            return;
        }
    }
    let listener = cx.spawn(async move |cx| {
        while let Ok(incoming) = rx.recv().await {
            cx.update(|cx| receive(incoming, cx));
        }
    });
    cx.default_global::<Feed>().listener = Some(listener);
}

/// Watches what the followed agents write.
fn watch(settings: &AgentsSettings, cx: &mut App) {
    if cx.default_global::<Feed>().writes.is_none() {
        let (tx, rx) = async_channel::unbounded();
        let listener = cx.spawn(async move |cx| {
            while let Ok(agent) = rx.recv().await {
                cx.update(|cx| {
                    if matches!(agent, Agent::Claude | Agent::Codex) {
                        follow_up(agent, true, cx);
                    }
                    scan(BTreeSet::from([agent]), cx);
                });
            }
        });
        cx.default_global::<Feed>().writes = Some((tx, listener));
    }
    let feed = cx.default_global::<Feed>();
    let Some((tx, _)) = &feed.writes else { return };
    for agent in READ {
        if !agent_on(settings, agent) {
            feed.watches.remove(&agent);
            feed.follow_up.remove(&agent);
            feed.discover.remove(&agent);
        } else if !feed.watches.contains_key(&agent)
            && let Some(watch) = Watch::start("agents-watch", PACE, move || sources(agent), agent, tx.clone())
        {
            feed.watches.insert(agent, watch);
        }
    }
    if !settings.open_code {
        feed.pulse = None;
    }
}

fn sources(agent: Agent) -> Sources {
    let folder = |recursive| Source { recursive, files: Vec::new() };
    let source = match agent {
        Agent::Claude => {
            let Some(root) = claude::root() else { return Sources::new() };
            return [(root.join("sessions"), folder(false)), (root.join("projects"), folder(true))].into();
        }
        Agent::Codex => codex::sessions_root().map(|dir| (dir, folder(true))),
        Agent::Antigravity => zuno_core::antigravity::root().map(|dir| (dir, folder(false))),
        Agent::OpenCode => opencode::database().and_then(|db| {
            let files = opencode::files(&db).to_vec();
            Some((db.parent()?.to_path_buf(), Source { recursive: false, files }))
        }),
        Agent::Gemini => None,
    };
    source.into_iter().collect()
}

/// Read known files immediately. Group the more expensive search for newly active logs,
/// and check working sessions even when Windows does not signal the last write.
fn follow_up(agent: Agent, discover: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if let Some((_, search)) = feed.follow_up.get_mut(&agent) {
        *search |= discover;
        return;
    }
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(PULSE).await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            let Some((_, search)) = feed.follow_up.remove(&agent) else { return };
            if search {
                feed.discover.insert(agent);
            }
            if search || working(&feed.sessions, agent) {
                scan(BTreeSet::from([agent]), cx);
            }
        });
    });
    cx.default_global::<Feed>().follow_up.insert(agent, (task, discover));
}

fn working(sessions: &Sessions, agent: Agent) -> bool {
    sessions.all().iter().any(|s| s.agent == agent && s.state != State::Done && s.request.is_none())
}

/// Looks at OpenCode's database until its process `pid` ends.
fn pulse(pid: u32, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let (Some(readers), Some((tx, _)), Some(db)) = (feed.readers.clone(), &feed.writes, opencode::database()) else {
        return;
    };
    let (tx, since, executor) = (tx.clone(), unix_now(), cx.background_executor().clone());
    let looking = cx.background_spawn(async move {
        loop {
            executor.timer(PULSE).await;
            if !process::alive(pid, since) {
                break;
            }
            if readers.lock().unwrap_or_else(PoisonError::into_inner).opencode.is_stale(&db) {
                let _ = tx.try_send(Agent::OpenCode);
            }
        }
    });
    let pulse = cx.spawn(async move |cx| {
        looking.await;
        cx.update(|cx| {
            cx.default_global::<Feed>().pulse = None;
            scan(BTreeSet::from([Agent::OpenCode]), cx);
        });
    });
    cx.default_global::<Feed>().pulse = Some(pulse);
}

fn agent_on(settings: &AgentsSettings, agent: Agent) -> bool {
    match agent {
        Agent::Claude => settings.claude,
        Agent::Codex => settings.codex,
        Agent::Antigravity => settings.antigravity,
        Agent::Gemini => settings.gemini,
        Agent::OpenCode => settings.open_code,
    }
}

fn receive(incoming: Incoming, cx: &mut App) {
    let Incoming { line, responder } = incoming;
    let feed = cx.default_global::<Feed>();
    let Some(settings) = feed.settings.clone() else { return responder.send(&Reply::pass().line()) };
    let Some(envelope) = Envelope::parse(&line) else {
        return responder.send(&Reply::pass().line());
    };
    if envelope.agent == Agent::Antigravity || !agent_on(&settings, envelope.agent) {
        return responder.send(&Reply::pass().line());
    }
    let event = HookEvent::of(&envelope);
    if event.session_id.is_empty() {
        return responder.send(&Reply::pass().line());
    }
    let now = unix_now();
    if event.kind == Some(EventKind::PermissionRequest)
        || (event.kind == Some(EventKind::PreToolUse) && event.tool_name == "AskUserQuestion")
    {
        return request(envelope.agent, &event, &envelope.pids, responder, &settings, cx);
    }
    responder.send(&Reply::pass().line());
    let change = feed.sessions.apply(envelope.agent, &event, &envelope.pids, now);
    if matches!(event.kind, Some(EventKind::Stop | EventKind::SessionEnd)) {
        release_abandoned(feed);
    }
    if change == Change::Finished {
        finished(envelope.agent, &event.session_id, &settings, cx);
    }
    if change != Change::None {
        expire(cx);
        changed(cx);
    }
}

fn release_abandoned(feed: &mut Feed) {
    feed.pending.retain(|id, _| feed.sessions.all().iter().any(|s| s.requests().any(|r| r.id == *id)));
}

/// The sessions changed: the surfaces redraw and their clock follows.
fn changed(cx: &mut App) {
    live::changed(WidgetKind::Agents, cx);
    tick(cx);
}

/// Waits for the next change of a time on screen: the seconds left to answer, else the minutes a
/// session has been going. Nothing runs while the widget is out of sight or every session ended.
fn tick(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.clock = None;
    if !feed.visible {
        return;
    }
    let now = unix_now();
    let live = feed.sessions.all().iter().filter(|s| s.state != State::Done);
    let next = live.map(|s| if s.request.is_some() { 1 } else { 60 - (now - s.turn).rem_euclid(60) }).min();
    // How long ago the last ones ended.
    let next = next.or_else(|| feed.recent.besides(&feed.sessions).next().map(|_| 60));
    let Some(seconds) = next else { return };
    let clock = cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(seconds as u64)).await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            feed.pending.retain(|id, request| {
                if request.responder.connected() {
                    return true;
                }
                feed.sessions.resolve(*id, unix_now());
                false
            });
            changed(cx);
        });
    });
    cx.default_global::<Feed>().clock = Some(clock);
}

/// A permission request: the rules answer, or the user in the widget.
fn request(
    agent: Agent,
    event: &HookEvent,
    pids: &[u32],
    responder: pipe::Responder,
    settings: &AgentsSettings,
    cx: &mut App,
) {
    // Only the dock can present a complete questionnaire. Without it Claude keeps the prompt.
    let questions = if event.tool_name == "AskUserQuestion" {
        if agent != Agent::Claude || settings.requests != Requests::Widget || !super::dock::enabled(cx) {
            return responder.send(&Reply::pass().line());
        }
        let Some(form) = Questions::parse(&event.tool_input) else {
            return responder.send(&Reply::pass().line());
        };
        Some(form)
    } else {
        None
    };
    let category = rules::classify(&event.tool_name, &event.tool_input);
    let feed = cx.default_global::<Feed>();
    let allowed = feed.sessions.get(agent, &event.session_id).map(|s| s.allowed.clone()).unwrap_or_default();
    let verdict =
        if questions.is_some() { Verdict::Ask } else { rules::permission(agent, settings, category, &allowed) };
    let reply = match verdict {
        Verdict::Allow => Reply { decision: Decision::Allow, ..Reply::default() },
        Verdict::Deny => Reply {
            decision: Decision::Deny,
            message: Some(t(cx, "widgets.agents.denied.rule").into()),
            ..Reply::default()
        },
        Verdict::Pass => Reply::pass(),
        Verdict::Ask => {
            let id = feed.sessions.ask(agent, event, category, pids, settings.timeout_secs.max(5), unix_now());
            let wait = Duration::from_secs(u64::from(settings.timeout_secs.max(5)));
            let timeout = cx.spawn(async move |cx| {
                cx.background_executor().timer(wait).await;
                cx.update(|cx| timed_out(id, cx));
            });
            cx.default_global::<Feed>().pending.insert(id, Pending { responder, questions, _timeout: timeout });
            if settings.sound {
                std::thread::spawn(native::play_request_sound);
            }
            changed(cx);
            return;
        }
    };
    responder.send(&reply.line());
    // Answered by a rule: the session goes on.
    let feed = cx.default_global::<Feed>();
    feed.sessions.entry(agent, &event.session_id, &event.cwd, unix_now()).work(unix_now());
    changed(cx);
}

pub fn questions(id: u64, cx: &App) -> Option<&Questions> {
    cx.try_global::<Feed>()?.pending.get(&id)?.questions.as_ref()
}

pub fn choose(id: u64, question: usize, option: usize, cx: &mut App) {
    if let Some(form) = cx.default_global::<Feed>().pending.get_mut(&id).and_then(|p| p.questions.as_mut()) {
        form.choose(question, option);
        changed(cx);
    }
}

fn timed_out(id: u64, cx: &mut App) {
    let then = cx.default_global::<Feed>().settings.as_ref().map_or(Then::Deny, |s| s.then);
    let decision = if then == Then::Deny { Decision::Deny } else { Decision::Pass };
    reply(id, decision, "widgets.agents.denied.timeout", cx);
}

/// Answers request `id` from the widget.
pub fn answer(id: u64, decision: Decision, cx: &mut App) {
    reply(id, decision, "widgets.agents.denied.user", cx);
}

/// `denied` is the reason the agent reads when the answer is Deny.
fn reply(id: u64, decision: Decision, denied: &str, cx: &mut App) {
    let message = (decision == Decision::Deny).then(|| t(cx, denied).to_string());
    let feed = cx.default_global::<Feed>();
    let updated_input = if decision == Decision::Allow
        && let Some(form) = feed.pending.get(&id).and_then(|p| p.questions.as_ref())
    {
        let Some(input) = form.answered() else { return };
        Some(input)
    } else {
        None
    };
    let Some(pending) = feed.pending.remove(&id) else { return };
    pending.responder.send(&Reply { decision, message, updated_input }.line());
    feed.sessions.resolve(id, unix_now());
    changed(cx);
}

/// Allows request `id` and the rest of its category in that session (the shield).
pub fn allow_for_session(id: u64, cx: &mut App) {
    if questions(id, cx).is_some() {
        return;
    }
    let feed = cx.default_global::<Feed>();
    if let Some(session) = feed
        .sessions
        .all()
        .iter()
        .find(|s| s.request.as_ref().is_some_and(|r| r.id == id))
        .map(|s| (s.agent, s.id.clone()))
        && let Some(session) = feed.sessions.get_mut(session.0, &session.1)
        && let Some(category) = session.request.as_ref().map(|r| r.category)
        && !session.allowed.contains(&category)
    {
        session.allowed.push(category);
    }
    answer(id, Decision::Allow, cx);
}

/// Brings the session's terminal or editor to the front, else opens its folder.
pub fn open(session: &Session, _cx: &mut App) {
    if session.agent == Agent::Antigravity {
        std::thread::spawn(|| native::open_window(&process::Processes::snapshot().matching("antigravity.exe")));
        return;
    }
    let (agent, pids, cwd) = (session.agent, session.pids.clone(), session.cwd.clone());
    std::thread::spawn(move || {
        if native::open_window(&pids) {
            return;
        }
        let exe = match agent {
            Agent::Codex => Some("codex.exe"),
            Agent::Claude => Some("claude.exe"),
            _ => None,
        };
        if exe.is_some_and(|name| native::open_window(&process::Processes::snapshot().matching(name))) {
            return;
        }
        if !cwd.is_empty() {
            let _ = std::process::Command::new("explorer.exe").arg(&cwd).spawn();
        }
    });
}

fn finished(agent: Agent, id: &str, settings: &AgentsSettings, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(session) = feed.sessions.get(agent, id) else { return };
    let body = format!("{} · {}", session.title, session.project);
    if settings.notify_done {
        let title = t_with(cx, "widgets.agents.notify.done", &[("agent", &agent.name())]).to_string();
        std::thread::spawn(move || {
            if let Err(e) = crate::toast::show(&title, &body) {
                eprintln!("agents: toast not shown: {e:?}");
            }
        });
    }
}

/// Drops finished sessions past "keep for" and waits for the next one to expire.
fn expire(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(keep) = feed.settings.as_ref().map(keep_secs) else { return };
    let now = unix_now();
    let old = feed.sessions.take_old(now, keep);
    if !old.is_empty() {
        feed.recent.remember(old);
        changed(cx);
    }
    let next = cx.default_global::<Feed>().sessions.next_expiry(keep);
    let expiry = next.map(|at| {
        let wait = Duration::from_secs((at - now).max(1) as u64);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            cx.update(expire);
        })
    });
    cx.default_global::<Feed>().expiry = expiry;
}

fn keep_secs(settings: &AgentsSettings) -> i64 {
    i64::from(settings.keep_minutes) * 60
}

/// Reads what `agents` wrote since the last time, on a worker thread; with all of [`READ`], looks for
/// the ones that went away too. Asked for during another read, it follows it.
fn scan(agents: BTreeSet<Agent>, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let (Some(readers), Some(settings)) = (feed.readers.clone(), feed.settings.clone()) else { return };
    if feed.scanning {
        feed.queued.extend(agents);
        return;
    }
    feed.scanning = true;
    let discover: BTreeSet<_> = agents.iter().copied().filter(|agent| feed.discover.remove(agent)).collect();
    let everything = READ.iter().all(|agent| agents.contains(agent));
    let known = feed.sessions.all().to_vec();
    let watched = if everything { feed.sessions.watched() } else { Vec::new() };
    let find_opencode = feed.pulse.is_none() && settings.open_code && agents.contains(&Agent::OpenCode);
    let (state, now, keep) = (readers.clone(), unix_now(), keep_secs(&settings));
    cx.spawn(async move |cx| {
        let work = cx.background_spawn(async move {
            let begun = Instant::now();
            let mut readers = readers.lock().unwrap_or_else(PoisonError::into_inner);
            if discover.contains(&Agent::Claude) {
                readers.claude.rediscover();
            }
            if discover.contains(&Agent::Codex) {
                readers.codex.rediscover();
            }
            let on = agents.into_iter().filter(|agent| agent_on(&settings, *agent));
            let mut old = Vec::new();
            let read: Vec<(Agent, Sessions, bool)> = on
                .map(|agent| {
                    let mut found = readers.read(agent, &known, now).unwrap_or_default();
                    let missing = found.all().is_empty()
                        && !sources(agent).iter().any(|(dir, source)| {
                            if source.files.is_empty() {
                                dir.read_dir().is_ok()
                            } else {
                                source.files.iter().any(|path| path.is_file())
                            }
                        });
                    old.extend(found.take_old(now, keep));
                    (agent, found, missing)
                })
                .collect();
            let mut gone = watched;
            gone.retain(|session| session.is_gone(now, process::alive));
            let settling = readers.claude.settling();
            let installed = || opencode::database().is_some_and(|db| db.is_file());
            let opencode = (find_opencode && installed()).then(opencode::process).flatten();
            (read, old, gone, settling, opencode, begun.elapsed())
        });
        let (read, old, gone, settling, opencode, took) = work.await;
        // Removed meanwhile, or removed and placed again.
        let is_current = |feed: &Feed| feed.readers.as_ref().is_some_and(|current| Arc::ptr_eq(current, &state));
        cx.update(|cx| {
            if !is_current(cx.default_global::<Feed>()) {
                return;
            }
            apply(read, old, &gone, now, cx);
            if settling {
                cx.default_global::<Feed>().queued.insert(Agent::Claude);
            }
            if let Some(pid) = opencode {
                pulse(pid, cx);
            }
            if everything {
                let wait = if cx.default_global::<Feed>().visible { SHOWING } else { HIDDEN };
                let timer = cx.spawn(async move |cx| {
                    cx.background_executor().timer(wait).await;
                    cx.update(|cx| scan(READ.into(), cx));
                });
                cx.default_global::<Feed>().scan_timer = Some(timer);
            }
        });
        cx.background_executor().timer((took * REST_TIMES).clamp(REST, REST_MAX)).await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            if !is_current(feed) {
                return;
            }
            feed.scanning = false;
            let queued = std::mem::take(&mut feed.queued);
            if !queued.is_empty() {
                scan(queued, cx);
            }
        });
    })
    .detach();
}

/// Takes what a read at `now` found, and tells of the turns that ended.
fn apply(read: Vec<(Agent, Sessions, bool)>, old: Vec<Session>, gone: &[Watched], now: i64, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(settings) = feed.settings.clone() else { return };
    let before = feed.sessions.clone();
    let abandoned = feed.sessions.end_gone(gone, now);
    // Dropped: nobody reads the answer any more.
    feed.pending.retain(|id, _| !abandoned.contains(id));
    let mut ended = Vec::new();
    let mut sources_changed = false;
    for (agent, found, missing) in read.iter().filter(|(agent, ..)| agent_on(&settings, *agent)) {
        sources_changed |= if *missing { feed.unavailable.insert(*agent) } else { feed.unavailable.remove(agent) };
        let since = feed.read_at.insert(*agent, now);
        ended.extend(feed.sessions.merge(found, *agent, since).into_iter().map(|id| (*agent, id)));
    }
    let old = old.into_iter().filter(|s| agent_on(&settings, s.agent)).collect();
    let different = feed.recent.remember(old) | (feed.sessions != before);
    for (agent, found, _) in read {
        if agent != Agent::OpenCode && agent_on(&settings, agent) && working(&found, agent) {
            follow_up(agent, false, cx);
        }
    }
    for (agent, id) in ended {
        finished(agent, &id, &settings, cx);
    }
    expire(cx);
    if different || sources_changed {
        changed(cx);
    }
}
