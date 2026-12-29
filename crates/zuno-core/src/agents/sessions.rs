//! The sessions the widget shows, built from hook events and session files. Pure: time is passed
//! in (Unix seconds).

use std::collections::{BTreeSet, VecDeque};

use super::{
    Agent, project_name,
    protocol::{EventKind, HookEvent},
    rules::{self, Doing},
};
use crate::widgets::agents::Category;

/// A session that works without a word for this long (seconds) and whose process is unknown is
/// taken as closed; it comes back with its next event.
const SILENT_FOR: i64 = 30 * 60;
/// An agent may write what happened this much later (seconds). Anything older than the last read by
/// more than this is history: a log copied, moved or written again.
const LATE: i64 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Working,
    /// A permission request waits for an answer (in the widget or the agent's terminal).
    Waiting,
    /// The turn ended (or the session closed): waiting for the next prompt.
    Done,
}

/// A permission request asked in the widget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub category: Category,
    pub tool: String,
    /// The command, file or address.
    pub text: String,
    pub asked_at: i64,
    /// Seconds it waits for an answer.
    pub wait: u32,
}

impl Request {
    /// Seconds left to answer.
    pub fn left(&self, now: i64) -> i64 {
        (self.asked_at + i64::from(self.wait) - now).clamp(0, i64::from(self.wait))
    }

    /// The text in one line; an ellipsis tells there is more.
    pub fn headline(&self) -> String {
        let mut lines = self.text.lines().filter(|line| !line.trim().is_empty());
        let first = lines.next().unwrap_or_default().trim();
        if lines.next().is_some() { format!("{first} …") } else { first.to_string() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub agent: Agent,
    pub id: String,
    pub cwd: String,
    pub project: String,
    /// The agent's session name, else its project or the agent itself.
    pub title: String,
    pub state: State,
    /// What it is doing now.
    pub doing: Option<(Doing, String)>,
    pub added: u32,
    pub removed: u32,
    pub files: BTreeSet<String>,
    pub tokens: Option<u64>,
    pub started: i64,
    /// When the current or last turn started.
    pub turn: i64,
    pub updated: i64,
    /// Previous scan when this turn was first seen running. Later scans can still see a stale file.
    live_since: Option<i64>,
    pub finished: Option<i64>,
    /// Done because a turn ended, not just opened and waiting for its first prompt.
    pub ran: bool,
    /// The turn did not reach its end: stopped by the user, or the agent was closed.
    pub interrupted: bool,
    pub model: String,
    /// Sub-agents working for it now.
    pub helpers: usize,
    /// Asked in the widget, waiting for the user.
    pub request: Option<Request>,
    queued: VecDeque<Request>,
    /// Categories the user allowed for the rest of this session.
    pub allowed: Vec<Category>,
    /// The agent's process and its ancestors: whether it is still there, and its terminal.
    pub pids: Vec<u32>,
    /// The session's transcript file, when the agent reports it.
    pub transcript: String,
}

/// A live session to look for ([`Sessions::watched`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watched {
    agent: Agent,
    id: String,
    pid: Option<u32>,
    updated: i64,
    asked: bool,
}

impl Watched {
    /// Whether its agent is gone. `alive` tells if a process that was there at a time still is.
    pub fn is_gone(&self, now: i64, alive: impl Fn(u32, i64) -> bool) -> bool {
        match self.pid {
            Some(pid) => !alive(pid, self.updated),
            None => !self.asked && now - self.updated >= SILENT_FOR,
        }
    }
}

impl Session {
    pub fn new(agent: Agent, id: &str, cwd: &str, now: i64) -> Self {
        let project = project_name(cwd);
        Self {
            agent,
            id: id.to_string(),
            cwd: cwd.to_string(),
            title: fallback_title(agent, &project).to_owned(),
            project,
            state: State::Working,
            doing: None,
            added: 0,
            removed: 0,
            files: BTreeSet::new(),
            tokens: None,
            started: now,
            turn: now,
            updated: now,
            live_since: None,
            finished: None,
            ran: false,
            interrupted: false,
            model: String::new(),
            helpers: 0,
            request: None,
            queued: VecDeque::new(),
            allowed: Vec::new(),
            pids: Vec::new(),
            transcript: String::new(),
        }
    }

    pub fn requests(&self) -> impl Iterator<Item = &Request> {
        self.request.iter().chain(&self.queued)
    }

    pub fn key(&self) -> (Agent, &str) {
        (self.agent, &self.id)
    }

    /// Whether the agent supplied a distinct session name.
    pub fn titled(&self) -> bool {
        self.title != fallback_title(self.agent, &self.project)
    }

    pub fn set_title(&mut self, name: &str) {
        if let Some(title) = title_of(name) {
            self.title = title;
        }
    }

    pub fn set_cwd(&mut self, cwd: &str) {
        if cwd.is_empty() || cwd == self.cwd {
            return;
        }
        let titled = self.titled();
        self.cwd = cwd.to_string();
        self.project = project_name(cwd);
        if !titled {
            self.title = fallback_title(self.agent, &self.project).to_owned();
        }
    }

    /// Takes what the agent's files say about this session.
    fn update(&mut self, read: &Session) {
        self.set_cwd(&read.cwd);
        if read.titled() || !read.project.is_empty() || self.project.is_empty() {
            self.title.clone_from(&read.title);
        }
        (self.added, self.removed, self.files) = (read.added, read.removed, read.files.clone());
        self.tokens = read.tokens.or(self.tokens);
        self.started = self.started.min(read.started);
        self.model.clone_from(&read.model);
        self.helpers = read.helpers;
        if self.pids.is_empty() {
            self.pids.clone_from(&read.pids);
        }
        if read.updated < self.updated {
            return;
        }
        // The end came first, from a hook: the file still tells how the turn was going.
        if self.ran && read.state != State::Done && self.finished.is_some_and(|at| read.updated <= at) {
            return;
        }
        self.updated = read.updated;
        self.turn = read.turn;
        if self.request.is_some() {
            return;
        }
        // An end that was told stays told, however little the file says of its turn.
        self.ran = read.ran || (self.ran && self.finished == read.finished);
        (self.state, self.finished, self.interrupted) = (read.state, read.finished, read.interrupted);
        self.doing.clone_from(&read.doing);
    }

    pub fn add_diff(&mut self, added: u32, removed: u32, files: impl IntoIterator<Item = String>) {
        self.added += added;
        self.removed += removed;
        self.files.extend(files.into_iter().filter(|f| !f.is_empty()));
    }

    /// The turn stopped before its end.
    pub fn interrupt(&mut self, now: i64) {
        self.finish(now);
        self.interrupted = true;
    }

    /// Open and idle: nothing was asked since `now`, so no turn ended.
    pub fn rest(&mut self, now: i64) {
        self.finish(now);
        self.ran = false;
    }

    pub fn finish(&mut self, now: i64) {
        self.state = State::Done;
        self.live_since = None;
        self.ran = true;
        self.interrupted = false;
        self.helpers = 0;
        self.finished = Some(now);
        self.updated = now;
        self.request = None;
        self.queued.clear();
        self.doing = None;
    }

    /// Seconds the current turn has been going, or the last one took.
    pub fn elapsed(&self, now: i64) -> i64 {
        (self.finished.unwrap_or(now) - self.turn).max(0)
    }

    pub fn work(&mut self, now: i64) {
        if self.state == State::Done {
            self.finished = None;
            self.interrupted = false;
            self.turn = now;
        }
        if self.request.is_none() {
            self.state = State::Working;
        }
        self.updated = now;
    }
}

/// `text` without the project folder when it is a path inside it ("docs/decisions.md").
pub(super) fn relative(text: &str, cwd: &str) -> String {
    let base = cwd.trim_end_matches(['/', '\\']);
    let rest = (!base.is_empty() && text.len() > base.len() && text.is_char_boundary(base.len()))
        .then(|| (&text[..base.len()], &text[base.len()..]))
        .filter(|(head, rest)| head.eq_ignore_ascii_case(base) && rest.starts_with(['/', '\\']))
        .map(|(_, rest)| rest[1..].replace('\\', "/"));
    rest.unwrap_or_else(|| text.to_string())
}

fn fallback_title(agent: Agent, project: &str) -> &str {
    if project.is_empty() { agent.name() } else { project }
}

pub fn title_of(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// What a hook event changed, for the app's notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    None,
    Updated,
    /// The turn finished (notify when done).
    Finished,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sessions {
    list: Vec<Session>,
    next_request: u64,
}

impl Sessions {
    pub fn all(&self) -> &[Session] {
        &self.list
    }

    pub fn get(&self, agent: Agent, id: &str) -> Option<&Session> {
        self.list.iter().find(|s| s.key() == (agent, id))
    }

    pub fn get_mut(&mut self, agent: Agent, id: &str) -> Option<&mut Session> {
        self.list.iter_mut().find(|s| s.key() == (agent, id))
    }

    /// The session of `id`, created when it is new.
    pub fn entry(&mut self, agent: Agent, id: &str, cwd: &str, now: i64) -> &mut Session {
        let index = match self.list.iter().position(|s| s.key() == (agent, id)) {
            Some(i) => i,
            None => {
                self.list.push(Session::new(agent, id, cwd, now));
                self.list.len() - 1
            }
        };
        let session = &mut self.list[index];
        session.set_cwd(cwd);
        session
    }

    /// Adds a session read from an agent's files.
    pub fn push(&mut self, session: Session) {
        self.list.push(session);
    }

    /// Ends the sessions `gone` picks: their agent was closed without a word, at their last one.
    pub(super) fn close(&mut self, gone: impl Fn(&Session) -> bool) {
        for session in self.list.iter_mut().filter(|s| gone(s)) {
            session.interrupt(session.updated);
        }
    }

    /// Takes the sessions of `agent` read from its files. The files know what was said, changed and
    /// used; the state comes from whoever spoke last, a hook or the file. `since` is the last read
    /// (`None`: this is the first one). Returns the sessions whose turn ended, each end once: those
    /// that were going at the last read, and turns that started and ended after it. Whatever else
    /// is done, like an old session that was just opened, is not news.
    pub fn merge(&mut self, read: &Sessions, agent: Agent, since: Option<i64>) -> Vec<String> {
        let mut ended = Vec::new();
        for theirs in read.list.iter().filter(|s| s.agent == agent) {
            let ours = self.list.iter_mut().find(|s| s.key() == theirs.key());
            let news =
                !theirs.interrupted && theirs.finished.is_some_and(|at| has_ended(ours.as_deref(), theirs, at, since));
            if news {
                ended.push(theirs.id.clone());
            }
            let session = match ours {
                Some(ours) => {
                    ours.update(theirs);
                    ours.ran |= news;
                    ours
                }
                None => {
                    self.list.push(theirs.clone());
                    self.list.last_mut().unwrap()
                }
            };
            session.live_since = if session.state == State::Done { None } else { session.live_since.or(since) };
        }
        ended
    }

    /// The live sessions to look for: the agent's process, when it is known, and the last event.
    pub fn watched(&self) -> Vec<Watched> {
        let live = self.list.iter().filter(|s| s.state != State::Done);
        live.map(|s| Watched {
            agent: s.agent,
            id: s.id.clone(),
            pid: s.pids.first().copied(),
            updated: s.updated,
            asked: s.request.is_some(),
        })
        .collect()
    }

    /// Ends the sessions whose agent is gone, unless they gave signs of life since they were
    /// looked for. Returns the requests nobody waits for any more.
    pub fn end_gone(&mut self, gone: &[Watched], now: i64) -> Vec<u64> {
        let mut requests = Vec::new();
        for lost in gone {
            let Some(session) = self.get_mut(lost.agent, &lost.id) else { continue };
            if session.updated != lost.updated || session.state == State::Done {
                continue;
            }
            requests.extend(session.requests().map(|r| r.id));
            session.interrupt(now);
        }
        requests
    }

    /// Forgets every session of `agent` (it was turned off).
    pub fn remove_agent(&mut self, agent: Agent) {
        self.list.retain(|s| s.agent != agent);
    }

    /// Applies a hook event. A permission request is not applied here: the app asks the rules
    /// first ([`Self::ask`]).
    pub fn apply(&mut self, agent: Agent, event: &HookEvent, pids: &[u32], now: i64) -> Change {
        let Some(kind) = event.kind else { return Change::None };
        if event.session_id.is_empty() || kind == EventKind::Other {
            return Change::None;
        }
        let known = self.get(agent, &event.session_id).is_some();
        if !known && kind == EventKind::Notification && event.notification_type != "permission_prompt" {
            return Change::None;
        }
        let session = self.entry(agent, &event.session_id, &event.cwd, now);
        if !pids.is_empty() {
            session.pids = pids.to_vec();
        }
        if !event.transcript_path.is_empty() {
            session.transcript = event.transcript_path.clone();
        }
        match kind {
            // Also sent when a session is opened again or, in the middle of a turn, compacted.
            EventKind::SessionStart if known => {}
            EventKind::SessionStart => session.rest(now),
            EventKind::UserPromptSubmit => {
                session.work(now);
                session.doing = None;
            }
            EventKind::PreToolUse => {
                session.work(now);
                let (doing, text) = rules::describe(&event.tool_name, &event.tool_input);
                session.doing = Some((doing, relative(&text, &session.cwd)));
            }
            EventKind::PostToolUse => {
                let (added, removed, files) = rules::diff_of(&event.tool_name, &event.tool_input);
                session.add_diff(added, removed, files);
                session.work(now);
            }
            EventKind::Notification if event.notification_type == "permission_prompt" => {
                // The agent asks in its terminal (the rules passed, or Zuno was not asked).
                if session.request.is_none() {
                    session.state = State::Waiting;
                }
                session.updated = now;
            }
            EventKind::Notification => return Change::None,
            EventKind::Stop if session.state != State::Done => {
                session.finish(now);
                return Change::Finished;
            }
            // Closed in the middle of a turn.
            EventKind::SessionEnd if session.state != State::Done => session.interrupt(now),
            EventKind::Stop | EventKind::SessionEnd => (session.finished, session.updated) = (Some(now), now),
            EventKind::PermissionRequest | EventKind::Other => return Change::None,
        }
        Change::Updated
    }

    /// Opens a request in the widget, to be answered in `wait` seconds; returns its id.
    pub fn ask(
        &mut self,
        agent: Agent,
        event: &HookEvent,
        category: Category,
        pids: &[u32],
        wait: u32,
        now: i64,
    ) -> u64 {
        self.next_request += 1;
        let id = self.next_request;
        let text = if event.tool_name == "AskUserQuestion" {
            event.tool_input["questions"][0]["question"].as_str().unwrap_or(&event.tool_name).to_owned()
        } else {
            rules::request_text(&event.tool_name, &event.tool_input)
        };
        let session = self.entry(agent, &event.session_id, &event.cwd, now);
        if !pids.is_empty() {
            session.pids = pids.to_vec();
        }
        let request = Request { id, category, tool: event.tool_name.clone(), text, asked_at: now, wait };
        if session.request.is_some() {
            session.queued.push_back(request);
        } else {
            session.request = Some(request);
        }
        session.state = State::Waiting;
        session.finished = None;
        session.updated = now;
        id
    }

    /// Closes request `id` (answered, timed out or abandoned); the session goes on working.
    pub fn resolve(&mut self, id: u64, now: i64) -> Option<&mut Session> {
        let session = self.list.iter_mut().find(|s| s.requests().any(|r| r.id == id))?;
        if session.request.as_ref().is_some_and(|r| r.id == id) {
            session.request = session.queued.pop_front();
        } else {
            session.queued.retain(|r| r.id != id);
        }
        if session.request.is_none() {
            session.state = State::Working;
        }
        session.updated = now;
        Some(session)
    }

    /// Drops finished sessions older than `keep` seconds. True when something was dropped.
    pub fn prune(&mut self, now: i64, keep: i64) -> bool {
        !self.take_old(now, keep).is_empty()
    }

    /// Takes out the finished sessions older than `keep` seconds.
    pub fn take_old(&mut self, now: i64, keep: i64) -> Vec<Session> {
        self.list.extract_if(.., |s| s.finished.is_some_and(|at| now - at >= keep)).collect()
    }

    /// When the next finished session expires, if any.
    pub fn next_expiry(&self, keep: i64) -> Option<i64> {
        self.list.iter().filter_map(|s| s.finished).map(|at| at + keep).min()
    }

    /// Most urgent first: waiting (oldest request first), working, then finished; newest first.
    pub fn ordered(&self) -> Vec<&Session> {
        let mut list: Vec<&Session> = self.list.iter().collect();
        list.sort_by(|a, b| {
            rank(a).cmp(&rank(b)).then_with(|| match (&a.request, &b.request) {
                (Some(x), Some(y)) => x.id.cmp(&y.id),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                _ => b.updated.cmp(&a.updated),
            })
        });
        list
    }

    /// The session the dock follows by urgency, or the one that changed last.
    pub fn most_urgent(&self) -> Option<&Session> {
        self.ordered().into_iter().next()
    }

    pub fn latest(&self) -> Option<&Session> {
        self.list.iter().max_by_key(|s| s.updated)
    }

    /// Working, waiting and finished counts.
    pub fn counts(&self) -> (usize, usize, usize) {
        let count = |state| self.list.iter().filter(|s| s.state == state).count();
        (count(State::Working), count(State::Waiting), count(State::Done))
    }

    /// The oldest request waiting in the widget.
    pub fn first_request(&self) -> Option<(&Session, &Request)> {
        self.ordered().into_iter().find_map(|s| s.request.as_ref().map(|r| (s, r)))
    }

    pub fn agents(&self) -> Vec<Agent> {
        let set: BTreeSet<Agent> = self.list.iter().map(|s| s.agent).collect();
        set.into_iter().collect()
    }
}

/// The last finished sessions, for when none is going on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent(Vec<Session>);

impl Recent {
    /// Sessions remembered.
    const MAX: usize = 6;

    /// Adds sessions that left the list; of one already here, what is newer stays. True when
    /// something changed.
    pub fn remember(&mut self, old: Vec<Session>) -> bool {
        let before = self.0.clone();
        for session in old {
            self.0.retain(|s| s.key() != session.key() || s.finished > session.finished);
            if self.0.iter().all(|s| s.key() != session.key()) {
                self.0.push(session);
            }
        }
        self.0.sort_by_key(|s| std::cmp::Reverse(s.finished));
        self.0.truncate(Self::MAX);
        self.0 != before
    }

    pub fn remove_agent(&mut self, agent: Agent) {
        self.0.retain(|s| s.agent != agent);
    }

    /// Those that are not back in `live`, the last one first.
    pub fn besides<'a>(&'a self, live: &'a Sessions) -> impl Iterator<Item = &'a Session> {
        self.0.iter().filter(|s| live.get(s.agent, &s.id).is_none())
    }
}

/// Whether the turn that `theirs` tells ended `at` is news for `ours` ([`Sessions::merge`]).
fn has_ended(ours: Option<&Session>, theirs: &Session, at: i64, since: Option<i64>) -> bool {
    match ours {
        Some(ours) if ours.state != State::Done => {
            let current = ours.request.is_none() && theirs.updated >= ours.updated;
            current && ours.live_since.or(since).is_none_or(|since| at + LATE >= since)
        }
        _ => {
            let told = ours.filter(|s| s.ran).and_then(|s| s.finished);
            theirs.ran
                && since.is_some_and(|since| theirs.turn + LATE >= since)
                && told.is_none_or(|told| theirs.turn > told)
        }
    }
}

fn rank(session: &Session) -> u8 {
    match session.state {
        State::Waiting => 0,
        State::Working => 1,
        State::Done => 2,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn event(kind: EventKind, session: &str) -> HookEvent {
        HookEvent { kind: Some(kind), session_id: session.into(), cwd: r"C:\code\zuno".into(), ..Default::default() }
    }

    #[test]
    fn concurrent_requests_remain_ordered_even_when_another_expires() {
        let mut sessions = Sessions::default();
        let mut ask = |name| {
            sessions.ask(Agent::Claude, &event(EventKind::PermissionRequest, name), Category::EditFiles, &[], 60, 5)
        };
        let (first, second, third, fourth) = (ask("a"), ask("b"), ask("a"), ask("a"));
        sessions.resolve(third, 10);
        assert_eq!(sessions.first_request().unwrap().1.id, first);
        assert_eq!(sessions.resolve(first, 11).unwrap().state, State::Waiting);
        assert_eq!(sessions.first_request().unwrap().1.id, second);
        sessions.resolve(second, 11);
        assert_eq!(sessions.first_request().unwrap().1.id, fourth);
        assert!(sessions.resolve(first, 12).is_none());
        assert_eq!(sessions.resolve(fourth, 13).unwrap().state, State::Working);
    }

    #[test]
    fn sessions_that_leave_the_list_are_remembered_once() {
        let mut live = Sessions::default();
        for (id, at) in [("a", 10), ("b", 20), ("c", 95)] {
            live.entry(Agent::Claude, id, "/w/site", 1).finish(at);
        }
        let old = live.take_old(100, 60);
        assert_eq!((old.len(), live.all().len()), (2, 1));
        let mut recent = Recent::default();
        assert!(recent.remember(old.clone()));
        assert!(!recent.remember(old));
        let ids =
            |recent: &Recent, live: &Sessions| recent.besides(live).map(|s| s.id.clone()).collect::<Vec<_>>().join("");
        assert_eq!(ids(&recent, &live), "ba");
        // One that goes on again is live, not recent.
        live.entry(Agent::Claude, "b", "/w/site", 100);
        assert_eq!(ids(&recent, &live), "a");
        let many = (0..20).map(|i| {
            let mut session = Session::new(Agent::Codex, &i.to_string(), "/w/site", 1);
            session.finish(200 + i);
            session
        });
        recent.remember(many.collect());
        assert_eq!(recent.0.len(), Recent::MAX);
        recent.remove_agent(Agent::Codex);
        assert!(recent.0.is_empty());
    }

    #[test]
    fn a_session_follows_its_events() {
        let mut sessions = Sessions::default();
        let mut prompt = event(EventKind::UserPromptSubmit, "s1");
        prompt.prompt = "\nWidget registry refactor\nmore detail".into();
        assert_eq!(sessions.apply(Agent::Claude, &prompt, &[7, 8], 100), Change::Updated);
        let s = sessions.get(Agent::Claude, "s1").unwrap();
        assert_eq!((s.title.as_str(), s.project.as_str(), s.state), ("zuno", "zuno", State::Working));
        assert_eq!(s.pids, [7, 8]);

        let mut tool = event(EventKind::PreToolUse, "s1");
        tool.tool_name = "Bash".into();
        tool.tool_input = json!({ "command": "cargo test" });
        sessions.apply(Agent::Claude, &tool, &[], 110);
        assert_eq!(sessions.get(Agent::Claude, "s1").unwrap().doing, Some((Doing::Command, "cargo test".into())));
        assert_eq!(relative("C:\\code\\app\\docs\\a.md", "C:\\Code\\app"), "docs/a.md");
        assert_eq!(relative("C:\\code\\other\\a.md", "C:\\code\\app"), "C:\\code\\other\\a.md");
        assert_eq!(relative("cargo test", ""), "cargo test");

        let mut edit = event(EventKind::PostToolUse, "s1");
        edit.tool_name = "Edit".into();
        edit.tool_input = json!({ "file_path": "a.rs", "old_string": "x", "new_string": "y\nz" });
        sessions.apply(Agent::Claude, &edit, &[], 120);
        sessions.apply(Agent::Claude, &edit, &[], 121);
        let s = sessions.get(Agent::Claude, "s1").unwrap();
        assert_eq!((s.added, s.removed, s.files.len()), (4, 2, 1));

        assert_eq!(sessions.apply(Agent::Claude, &event(EventKind::Stop, "s1"), &[], 130), Change::Finished);
        let s = sessions.get(Agent::Claude, "s1").unwrap();
        assert_eq!((s.state, s.finished), (State::Done, Some(130)));
        // A second stop is no new finish; a new prompt works again.
        assert_eq!(sessions.apply(Agent::Claude, &event(EventKind::Stop, "s1"), &[], 131), Change::Updated);
        sessions.apply(Agent::Claude, &event(EventKind::UserPromptSubmit, "s1"), &[], 140);
        let s = sessions.get(Agent::Claude, "s1").unwrap();
        assert_eq!((s.state, s.finished, s.title.as_str()), (State::Working, None, "zuno"));
    }

    #[test]
    fn events_without_a_session_are_ignored() {
        let mut sessions = Sessions::default();
        assert_eq!(sessions.apply(Agent::Claude, &event(EventKind::Stop, ""), &[], 1), Change::None);
        assert!(sessions.all().is_empty());
    }

    #[test]
    fn requests_wait_then_resolve() {
        let mut sessions = Sessions::default();
        let mut request = event(EventKind::PermissionRequest, "s1");
        request.tool_name = "Bash".into();
        request.tool_input = json!({ "command": "git push" });
        let id = sessions.ask(Agent::Claude, &request, Category::Network, &[], 60, 10);
        let (session, asked) = sessions.first_request().unwrap();
        assert_eq!(
            (session.state, asked.text.as_str(), asked.category),
            (State::Waiting, "git push", Category::Network)
        );
        assert_eq!((asked.left(10), asked.left(30), asked.left(99)), (60, 40, 0));
        // Tool events while it waits do not hide the request.
        sessions.apply(Agent::Claude, &event(EventKind::PreToolUse, "s1"), &[], 11);
        assert_eq!(sessions.get(Agent::Claude, "s1").unwrap().state, State::Waiting);
        assert!(sessions.resolve(id, 12).is_some());
        assert!(sessions.resolve(id, 12).is_none());
        assert_eq!(sessions.get(Agent::Claude, "s1").unwrap().state, State::Working);
    }

    #[test]
    fn urgency_orders_waiting_working_then_done() {
        let mut sessions = Sessions::default();
        sessions.apply(Agent::Claude, &event(EventKind::SessionStart, "done"), &[], 1);
        sessions.apply(Agent::Claude, &event(EventKind::Stop, "done"), &[], 50);
        sessions.apply(Agent::Codex, &event(EventKind::UserPromptSubmit, "old"), &[], 2);
        sessions.apply(Agent::Claude, &event(EventKind::UserPromptSubmit, "new"), &[], 3);
        sessions.ask(Agent::Claude, &event(EventKind::PermissionRequest, "wait"), Category::EditFiles, &[], 60, 4);
        let ids: Vec<&str> = sessions.ordered().iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["wait", "new", "old", "done"]);
        assert_eq!(sessions.most_urgent().unwrap().id, "wait");
        assert_eq!(sessions.latest().unwrap().id, "done");
        assert_eq!(sessions.counts(), (2, 1, 1));
        assert_eq!(sessions.agents(), [Agent::Claude, Agent::Codex]);
    }

    #[test]
    fn finished_sessions_expire_after_keep() {
        let mut sessions = Sessions::default();
        sessions.apply(Agent::Claude, &event(EventKind::Stop, "a"), &[], 100);
        assert_eq!(sessions.next_expiry(600), Some(700));
        assert!(!sessions.prune(699, 600));
        assert!(sessions.prune(700, 600));
        assert!(sessions.all().is_empty());
    }

    #[test]
    fn session_names_are_preserved_and_can_be_removed() {
        let mut session = Session::new(Agent::Codex, "id", "", 0);
        assert_eq!(session.title, Agent::Codex.name());
        session.set_cwd("/work/demo");
        let long = "a".repeat(80);
        session.set_title(&long);
        assert_eq!(session.title, long);
        session.update(&Session::new(Agent::Codex, "id", "/work/demo", 1));
        assert_eq!(session.title, "demo");
    }

    fn read(id: &str, updated: i64) -> Session {
        Session::new(Agent::Claude, id, r"C:\code\zuno", updated)
    }

    #[test]
    fn a_read_tells_which_turns_ended() {
        let mut sessions = Sessions::default();
        let merge = |sessions: &mut Sessions, session: &Session, since| {
            let mut files = Sessions::default();
            files.push(session.clone());
            sessions.merge(&files, Agent::Claude, since)
        };
        let mut a = read("a", 100);
        a.finish(100);
        // The first read is old news; reading it again says nothing new.
        assert!(merge(&mut sessions, &a, None).is_empty());
        assert!(merge(&mut sessions, &a, Some(90)).is_empty());
        // A whole turn between two reads, and a session never seen before.
        a.turn = 160;
        a.finish(200);
        assert_eq!(merge(&mut sessions, &a, Some(150)), ["a"]);
        let mut b = read("b", 210);
        b.finish(215);
        assert_eq!(merge(&mut sessions, &b, Some(205)), ["b"]);
        // A stopped turn is not a finished one, nor is one the hook already told.
        a.interrupt(300);
        assert!(merge(&mut sessions, &a, Some(250)).is_empty());
        sessions.apply(Agent::Claude, &event(EventKind::UserPromptSubmit, "a"), &[], 400);
        assert_eq!(sessions.apply(Agent::Claude, &event(EventKind::Stop, "a"), &[], 410), Change::Finished);
        // The file is a step behind the hook, then catches up.
        let mut late = read("a", 408);
        late.turn = 400;
        assert!(merge(&mut sessions, &late, Some(405)).is_empty());
        assert_eq!(sessions.get(Agent::Claude, "a").unwrap().state, State::Done);
        a.turn = 400;
        a.finish(412);
        assert!(merge(&mut sessions, &a, Some(410)).is_empty());
        assert!(merge(&mut sessions, &a, Some(412)).is_empty());
    }

    #[test]
    fn a_late_completion_of_an_observed_turn_is_told_once() {
        for agent in [Agent::Claude, Agent::Codex, Agent::Antigravity] {
            let mut sessions = Sessions::default();
            let mut files = Sessions::default();
            files.push(Session::new(agent, "live", "", 100));
            sessions.merge(&files, agent, Some(99));
            sessions.merge(&files, agent, Some(120));
            files.list[0].finish(110);
            assert_eq!(sessions.merge(&files, agent, Some(125)), ["live"]);
            assert!(sessions.merge(&files, agent, Some(126)).is_empty());
        }
    }

    /// Opening an app lists its last session as idle since that moment, or writes its log again.
    #[test]
    fn only_turns_seen_going_are_news() {
        let mut sessions = Sessions::default();
        let merge = |sessions: &mut Sessions, session: &Session, since| {
            let mut files = Sessions::default();
            files.push(session.clone());
            sessions.merge(&files, Agent::Claude, Some(since))
        };
        // Opened while Zuno runs, never seen before.
        let mut old = read("old", 100);
        old.rest(1_000);
        assert!(merge(&mut sessions, &old, 990).is_empty());
        // Opened again later, and a log with its last turn told as if it were of now.
        old.rest(1_200);
        assert!(merge(&mut sessions, &old, 1_190).is_empty());
        let mut copied = read("copied", 100);
        copied.finish(1_300);
        assert!(merge(&mut sessions, &copied, 1_295).is_empty());
        // One of days ago read while its log is still being written: going, then done long ago.
        let mut rewritten = read("rewritten", 100);
        assert!(merge(&mut sessions, &rewritten, 1_300).is_empty());
        rewritten.finish(200);
        assert!(merge(&mut sessions, &rewritten, 1_301).is_empty());
        // The old one goes on with a new prompt: each of its ends is told, once.
        for start in [1_400, 1_500] {
            let mut going = read("old", start);
            going.turn = start;
            assert!(merge(&mut sessions, &going, start - 1).is_empty());
            going.finish(start + 40);
            assert_eq!(merge(&mut sessions, &going, start + 39), ["old"]);
            assert!(merge(&mut sessions, &going, start + 40).is_empty());
            assert!(merge(&mut sessions, &going, start + 41).is_empty());
        }
    }

    #[test]
    fn hooks_of_a_session_just_opened_or_closed_are_no_end() {
        let mut sessions = Sessions::default();
        let change = |sessions: &mut Sessions, kind, at| sessions.apply(Agent::Claude, &event(kind, "s"), &[], at);
        assert_eq!(change(&mut sessions, EventKind::Notification, 90), Change::None);
        assert!(sessions.all().is_empty());
        assert_eq!(change(&mut sessions, EventKind::SessionStart, 100), Change::Updated);
        let s = sessions.get(Agent::Claude, "s").unwrap();
        assert_eq!((s.state, s.ran), (State::Done, false));
        let mut idle = read("s", 90);
        idle.rest(101);
        let mut files = Sessions::default();
        files.push(idle);
        assert!(sessions.merge(&files, Agent::Claude, Some(99)).is_empty());
        assert_eq!(change(&mut sessions, EventKind::SessionEnd, 110), Change::Updated);
        // Compacting starts the session again in the middle of its turn.
        change(&mut sessions, EventKind::UserPromptSubmit, 120);
        change(&mut sessions, EventKind::SessionStart, 125);
        assert_eq!(sessions.get(Agent::Claude, "s").unwrap().state, State::Working);
        assert_eq!(change(&mut sessions, EventKind::Stop, 130), Change::Finished);
        // Closed before the end of a turn.
        change(&mut sessions, EventKind::UserPromptSubmit, 140);
        assert_eq!(change(&mut sessions, EventKind::SessionEnd, 150), Change::Updated);
        assert!(sessions.get(Agent::Claude, "s").unwrap().interrupted);
    }

    #[test]
    fn files_and_hooks_share_a_session() {
        let mut sessions = Sessions::default();
        let mut tool = event(EventKind::PreToolUse, "s");
        tool.tool_name = "Bash".into();
        tool.tool_input = json!({ "command": "cargo test" });
        sessions.apply(Agent::Claude, &tool, &[7], 100);
        let mut files = Sessions::default();
        let mut old = read("s", 90);
        old.set_title("Fix the parser");
        old.tokens = Some(12);
        old.add_diff(3, 1, ["a.rs".to_string()]);
        files.push(old);
        sessions.merge(&files, Agent::Claude, Some(80));
        let s = sessions.get(Agent::Claude, "s").unwrap();
        // The hook spoke last about the state; the file knows the rest.
        assert_eq!((s.title.as_str(), s.tokens, s.added, s.started), ("Fix the parser", Some(12), 3, 90));
        assert_eq!((s.doing.as_ref().map(|d| d.0), s.updated), (Some(Doing::Command), 100));
        // A request stays open whatever the file says.
        let id = sessions.ask(Agent::Claude, &tool, Category::OtherCommands, &[], 60, 110);
        files.list[0].finish(120);
        sessions.merge(&files, Agent::Claude, None);
        assert_eq!(sessions.get(Agent::Claude, "s").unwrap().state, State::Waiting);
        assert!(sessions.resolve(id, 121).is_some());
    }

    #[test]
    fn sessions_end_with_their_agent() {
        let mut sessions = Sessions::default();
        let tool = event(EventKind::PermissionRequest, "asks");
        sessions.apply(Agent::Claude, &event(EventKind::UserPromptSubmit, "here"), &[1], 100);
        sessions.apply(Agent::Claude, &event(EventKind::UserPromptSubmit, "closed"), &[2], 100);
        sessions.apply(Agent::Claude, &event(EventKind::UserPromptSubmit, "unknown"), &[], 100);
        let request = sessions.ask(Agent::Claude, &tool, Category::EditFiles, &[3], 60, 100);
        let gone = |sessions: &Sessions, now| {
            let mut watched = sessions.watched();
            watched.retain(|w| w.is_gone(now, |pid, _| pid == 1));
            watched
        };
        let lost = gone(&sessions, 160);
        assert_eq!(lost.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["closed", "asks"]);
        // "closed" spoke meanwhile (its number was reused, say): it is looked for again later.
        sessions.apply(Agent::Claude, &event(EventKind::PreToolUse, "closed"), &[1], 161);
        assert_eq!(sessions.end_gone(&lost, 162), [request]);
        let s = sessions.get(Agent::Claude, "asks").unwrap();
        assert_eq!((s.state, s.interrupted, s.finished), (State::Done, true, Some(162)));
        assert_eq!(sessions.get(Agent::Claude, "closed").unwrap().state, State::Working);
        // Without a process to look for, silence ends it.
        let lost = gone(&sessions, 100 + SILENT_FOR);
        assert_eq!(lost.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["unknown"]);
        sessions.end_gone(&lost, 3000);
        sessions.apply(Agent::Claude, &event(EventKind::PreToolUse, "unknown"), &[], 3001);
        let s = sessions.get(Agent::Claude, "unknown").unwrap();
        assert_eq!((s.state, s.interrupted), (State::Working, false));
    }

    #[test]
    fn a_request_keeps_every_line_of_its_command() {
        let mut sessions = Sessions::default();
        let event = HookEvent {
            session_id: "s".into(),
            tool_name: "Bash".into(),
            tool_input: serde_json::json!({ "command": "echo ok\nrm -rf build\n" }),
            ..HookEvent::default()
        };
        sessions.ask(Agent::Claude, &event, Category::Destructive, &[], 60, 1);
        let request = sessions.get(Agent::Claude, "s").unwrap().request.as_ref().unwrap();
        assert_eq!((request.text.as_str(), request.headline().as_str()), ("echo ok\nrm -rf build", "echo ok …"));
    }
}
