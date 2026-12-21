//! The live state behind every surface: sessions, requests waiting in the widget and the pipe the
//! hook helper talks to. Everything starts when the widget is placed and stops when it is removed
//! (no pipe, no timer). Codex session files are read every [`SHOWING`] while a surface shows the
//! widget, every [`HIDDEN`] otherwise.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use zuno_core::{
    agents::{
        Agent, codex, native, pipe,
        protocol::{Decision, Envelope, EventKind, HookEvent, Reply},
        rules::{self, Verdict},
        sessions::{Change, Session, Sessions, transcript_tokens},
        unix_now,
    },
    widgets::{
        WidgetKind,
        agents::{AgentsSettings, Then},
    },
};
use zuno_shell::gpui::{App, AppContext as _, Global, Task};
use zuno_ui::i18n::{t, t_with};

use crate::state::Store;

const SHOWING: Duration = Duration::from_secs(4);
const HIDDEN: Duration = Duration::from_secs(30);

/// A surface that can show the widget.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Hub,
    Desktop,
    Dock,
}

struct Incoming {
    line: String,
    responder: pipe::Responder,
}

struct Pending {
    responder: pipe::Responder,
    _timeout: Task<()>,
}

type CodexState = Arc<Mutex<(codex::Reader, Sessions)>>;

#[derive(Default)]
struct Feed {
    settings: Option<AgentsSettings>,
    sessions: Sessions,
    visible: [bool; 3],
    server: Option<pipe::Server>,
    /// Why the pipe could not be opened (another Zuno serves it).
    pipe_error: bool,
    listener: Option<Task<()>>,
    pending: HashMap<u64, Pending>,
    codex: Option<CodexState>,
    codex_timer: Option<Task<()>>,
    scanning: bool,
    expiry: Option<Task<()>>,
}

impl Global for Feed {}

/// The sessions as they are now.
pub fn sessions(cx: &App) -> Option<&Sessions> {
    let feed = cx.try_global::<Feed>()?;
    feed.settings.as_ref().map(|_| &feed.sessions)
}

/// The pipe could not be opened: hooks cannot reach this Zuno.
pub fn pipe_failed(cx: &App) -> bool {
    cx.try_global::<Feed>().is_some_and(|f| f.pipe_error)
}

pub fn set_visible(place: Place, visible: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.visible[place as usize] == visible {
        return;
    }
    let was = feed.visible.contains(&true);
    feed.visible[place as usize] = visible;
    if visible && !was {
        scan_codex(cx);
    }
}

/// Follows the config: the widget placed, removed or its settings changed.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let settings = config.widget_active(WidgetKind::Agents).then(|| config.agents().cloned()).flatten();
    let feed = cx.default_global::<Feed>();
    if feed.settings == settings {
        return;
    }
    let keep_changed = feed.settings.as_ref().map(|s| s.keep_minutes) != settings.as_ref().map(|s| s.keep_minutes);
    feed.settings = settings;
    let Some(settings) = feed.settings.clone() else {
        // Removed: stop listening; waiting requests fall back to the agents' own prompts.
        let feed = std::mem::take(cx.default_global::<Feed>());
        for (_, pending) in feed.pending {
            pending.responder.send(&Reply::pass().line());
        }
        cx.refresh_windows();
        return;
    };
    if feed.server.is_none() && !feed.pipe_error {
        listen(cx);
    }
    let feed = cx.default_global::<Feed>();
    if settings.codex {
        if feed.codex.is_none() {
            feed.codex = Some(Arc::new(Mutex::new(Default::default())));
            scan_codex(cx);
        }
    } else {
        feed.codex = None;
        feed.scanning = false;
        feed.codex_timer = None;
        feed.sessions.remove_agent(Agent::Codex);
    }
    if keep_changed {
        expire(cx);
    }
    cx.refresh_windows();
}

fn listen(cx: &mut App) {
    let (tx, rx) = async_channel::unbounded::<Incoming>();
    let name = pipe::name(pipe::isolated_tag().as_deref());
    let server = pipe::serve(&name, move |line, responder| {
        let _ = tx.send_blocking(Incoming { line, responder });
    });
    let feed = cx.default_global::<Feed>();
    match server {
        Ok(server) => feed.server = Some(server),
        Err(e) => {
            eprintln!("agents: pipe {name} not opened: {e}");
            feed.pipe_error = true;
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

fn agent_on(settings: &AgentsSettings, agent: Agent) -> bool {
    match agent {
        Agent::Claude => settings.claude,
        Agent::Codex => settings.codex,
        Agent::Gemini => settings.gemini,
    }
}

fn receive(incoming: Incoming, cx: &mut App) {
    let Incoming { line, responder } = incoming;
    let feed = cx.default_global::<Feed>();
    let Some(settings) = feed.settings.clone() else { return responder.send(&Reply::pass().line()) };
    let Some(envelope) = Envelope::parse(&line) else {
        return responder.send(&Reply::pass().line());
    };
    if !agent_on(&settings, envelope.agent) {
        return responder.send(&Reply::pass().line());
    }
    let event = HookEvent::of(&envelope);
    let now = unix_now();
    if event.kind == Some(EventKind::PermissionRequest) {
        return request(envelope.agent, &event, &envelope.pids, responder, &settings, cx);
    }
    responder.send(&Reply::pass().line());
    let change = feed.sessions.apply(envelope.agent, &event, &envelope.pids, now);
    if change == Change::Finished {
        finished(envelope.agent, &event.session_id, &settings, cx);
    }
    if change != Change::None {
        expire(cx);
        cx.refresh_windows();
    }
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
    let category = rules::classify(&event.tool_name, &event.tool_input);
    let feed = cx.default_global::<Feed>();
    let allowed = feed.sessions.get(agent, &event.session_id).map(|s| s.allowed.clone()).unwrap_or_default();
    let reply = match rules::verdict(settings, category, &allowed) {
        Verdict::Allow => Reply { decision: Decision::Allow, message: None },
        Verdict::Deny => Reply { decision: Decision::Deny, message: Some(t(cx, "widgets.agents.denied.rule").into()) },
        Verdict::Pass => Reply::pass(),
        Verdict::Ask => {
            let id = feed.sessions.ask(agent, event, category, pids, unix_now());
            let wait = Duration::from_secs(u64::from(settings.timeout_secs.max(5)));
            let timeout = cx.spawn(async move |cx| {
                cx.background_executor().timer(wait).await;
                cx.update(|cx| timed_out(id, cx));
            });
            cx.default_global::<Feed>().pending.insert(id, Pending { responder, _timeout: timeout });
            if settings.sound {
                std::thread::spawn(native::play_request_sound);
            }
            cx.refresh_windows();
            return;
        }
    };
    responder.send(&reply.line());
    // Answered by a rule: the session goes on.
    let feed = cx.default_global::<Feed>();
    feed.sessions.entry(agent, &event.session_id, &event.cwd, unix_now()).work(unix_now());
    cx.refresh_windows();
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
    let Some(pending) = feed.pending.remove(&id) else { return };
    pending.responder.send(&Reply { decision, message }.line());
    feed.sessions.resolve(id, unix_now());
    cx.refresh_windows();
}

/// Allows request `id` and the rest of its category in that session (the shield).
pub fn allow_for_session(id: u64, cx: &mut App) {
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
    let (pids, cwd) = (session.pids.clone(), session.cwd.clone());
    std::thread::spawn(move || {
        if !native::open_window(&pids) && !cwd.is_empty() {
            let _ = std::process::Command::new("explorer.exe").arg(&cwd).spawn();
        }
    });
}

fn finished(agent: Agent, id: &str, settings: &AgentsSettings, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(session) = feed.sessions.get(agent, id) else { return };
    let transcript = (settings.show_tokens && agent == Agent::Claude && !session.transcript.is_empty())
        .then(|| session.transcript.clone());
    let body = format!("{} · {}", session.title, session.project);
    if settings.notify_done {
        let title = t_with(cx, "widgets.agents.notify.done", &[("agent", &agent.name())]).to_string();
        std::thread::spawn(move || {
            if let Err(e) = crate::toast::show(&title, &body) {
                eprintln!("agents: toast not shown: {e:?}");
            }
        });
    }
    if let Some(path) = transcript {
        let id = id.to_string();
        cx.spawn(async move |cx| {
            let tokens = cx
                .background_spawn(async move { std::fs::read_to_string(path).map(|t| transcript_tokens(&t)).ok() })
                .await;
            cx.update(|cx| {
                if let Some(session) = cx.default_global::<Feed>().sessions.get_mut(agent, &id) {
                    session.tokens = tokens;
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }
}

/// Drops finished sessions past "keep for" and waits for the next one to expire.
fn expire(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(keep) = feed.settings.as_ref().map(|s| i64::from(s.keep_minutes) * 60) else { return };
    let now = unix_now();
    if feed.sessions.prune(now, keep) {
        if let Some(codex) = &feed.codex {
            codex.lock().unwrap_or_else(|e| e.into_inner()).1.prune(now, keep);
        }
        cx.refresh_windows();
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

fn scan_codex(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let (Some(state), Some(root)) = (feed.codex.clone(), codex::sessions_root()) else { return };
    if feed.scanning {
        return;
    }
    feed.scanning = true;
    let notify_done = feed.settings.as_ref().is_some_and(|s| s.notify_done);
    let scan_state = state.clone();
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move {
            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            let (reader, sessions) = &mut *guard;
            let finished = reader.scan(&root, sessions, unix_now());
            (sessions.clone(), finished)
        });
        let (codex_sessions, finished) = read.await;
        cx.update(|cx| {
            let feed = cx.default_global::<Feed>();
            if !feed.codex.as_ref().is_some_and(|current| Arc::ptr_eq(current, &scan_state)) {
                return;
            }
            feed.scanning = false;
            if feed.settings.as_ref().is_none_or(|s| !s.codex) {
                return;
            }
            let before = feed.sessions.clone();
            feed.sessions.merge_agent(&codex_sessions, Agent::Codex);
            let changed = feed.sessions != before;
            let settings = feed.settings.clone();
            if notify_done && let Some(settings) = &settings {
                for id in &finished {
                    finished_codex(id, settings, cx);
                }
            }
            expire(cx);
            if changed {
                cx.refresh_windows();
            }
            schedule_codex(cx);
        });
    })
    .detach();
}

fn finished_codex(id: &str, settings: &AgentsSettings, cx: &mut App) {
    finished(Agent::Codex, id, settings, cx);
}

fn schedule_codex(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.codex.is_none() {
        feed.codex_timer = None;
        return;
    }
    let wait = if feed.visible.contains(&true) { SHOWING } else { HIDDEN };
    let timer = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(scan_codex);
    });
    cx.default_global::<Feed>().codex_timer = Some(timer);
}
