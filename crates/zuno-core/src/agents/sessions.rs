//! The sessions the widget shows, built from hook events and session files. Pure: time is passed
//! in (Unix seconds).

use std::collections::BTreeSet;

use super::{
    Agent, project_name,
    protocol::{EventKind, HookEvent},
    rules::{self, Doing},
};
use crate::widgets::agents::Category;

/// Longest title kept, in characters.
const TITLE_MAX: usize = 60;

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub agent: Agent,
    pub id: String,
    pub cwd: String,
    pub project: String,
    /// The first prompt's first line, else the project.
    pub title: String,
    pub state: State,
    /// What it is doing now.
    pub doing: Option<(Doing, String)>,
    pub added: u32,
    pub removed: u32,
    pub files: BTreeSet<String>,
    pub tokens: Option<u64>,
    pub started: i64,
    pub updated: i64,
    pub finished: Option<i64>,
    /// Asked in the widget, waiting for the user.
    pub request: Option<Request>,
    /// Categories the user allowed for the rest of this session.
    pub allowed: Vec<Category>,
    /// The agent's process and its ancestors (to bring its terminal to the front).
    pub pids: Vec<u32>,
    /// The session's transcript file, when the agent reports it.
    pub transcript: String,
}

impl Session {
    fn new(agent: Agent, id: &str, cwd: &str, now: i64) -> Self {
        let project = project_name(cwd);
        Self {
            agent,
            id: id.to_string(),
            cwd: cwd.to_string(),
            title: project.clone(),
            project,
            state: State::Working,
            doing: None,
            added: 0,
            removed: 0,
            files: BTreeSet::new(),
            tokens: None,
            started: now,
            updated: now,
            finished: None,
            request: None,
            allowed: Vec::new(),
            pids: Vec::new(),
            transcript: String::new(),
        }
    }

    pub fn key(&self) -> (Agent, &str) {
        (self.agent, &self.id)
    }

    /// Whether the title came from a prompt (else it is the project's name).
    fn titled(&self) -> bool {
        self.title != self.project
    }

    pub fn set_title(&mut self, prompt: &str) {
        if let Some(title) = title_of(prompt) {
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
            self.title = self.project.clone();
        }
    }

    pub fn add_diff(&mut self, added: u32, removed: u32, files: impl IntoIterator<Item = String>) {
        self.added += added;
        self.removed += removed;
        self.files.extend(files.into_iter().filter(|f| !f.is_empty()));
    }

    pub fn finish(&mut self, now: i64) {
        self.state = State::Done;
        self.finished = Some(now);
        self.updated = now;
        self.request = None;
        self.doing = None;
    }

    pub fn work(&mut self, now: i64) {
        if self.state == State::Done {
            self.finished = None;
        }
        if self.request.is_none() {
            self.state = State::Working;
        }
        self.updated = now;
    }
}

/// `text` without the project folder when it is a path inside it ("docs/decisions.md").
fn relative(text: &str, cwd: &str) -> String {
    let base = cwd.trim_end_matches(['/', '\\']);
    let rest = (!base.is_empty() && text.len() > base.len() && text.is_char_boundary(base.len()))
        .then(|| (&text[..base.len()], &text[base.len()..]))
        .filter(|(head, rest)| head.eq_ignore_ascii_case(base) && rest.starts_with(['/', '\\']))
        .map(|(_, rest)| rest[1..].replace('\\', "/"));
    rest.unwrap_or_else(|| text.to_string())
}

/// A prompt's first non-empty line, shortened.
pub fn title_of(prompt: &str) -> Option<String> {
    let line = prompt.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('<'))?;
    let mut title: String = line.chars().take(TITLE_MAX).collect();
    if line.chars().count() > TITLE_MAX {
        title.push('…');
    }
    Some(title)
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

    /// Takes the sessions of `agent` from `other` (a background read), keeping the requests, pids
    /// and session allows this list holds.
    pub fn merge_agent(&mut self, other: &Sessions, agent: Agent) {
        for theirs in other.list.iter().filter(|s| s.agent == agent) {
            match self.list.iter_mut().find(|s| s.key() == theirs.key()) {
                Some(ours) if *ours == *theirs => {}
                Some(ours) => {
                    let (request, allowed, pids) =
                        (ours.request.take(), std::mem::take(&mut ours.allowed), std::mem::take(&mut ours.pids));
                    *ours = theirs.clone();
                    if request.is_some() {
                        ours.state = State::Waiting;
                    }
                    (ours.request, ours.allowed, ours.pids) = (request, allowed, pids);
                }
                None => self.list.push(theirs.clone()),
            }
        }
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
        let session = self.entry(agent, &event.session_id, &event.cwd, now);
        if !pids.is_empty() {
            session.pids = pids.to_vec();
        }
        if !event.transcript_path.is_empty() {
            session.transcript = event.transcript_path.clone();
        }
        match kind {
            EventKind::SessionStart => session.work(now),
            EventKind::UserPromptSubmit => {
                if !session.titled() {
                    session.set_title(&event.prompt);
                }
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
            EventKind::Stop | EventKind::SessionEnd => {
                let was = session.state;
                session.finish(now);
                return if was == State::Done { Change::Updated } else { Change::Finished };
            }
            EventKind::PermissionRequest | EventKind::Other => return Change::None,
        }
        Change::Updated
    }

    /// Opens a request in the widget; returns its id.
    pub fn ask(&mut self, agent: Agent, event: &HookEvent, category: Category, pids: &[u32], now: i64) -> u64 {
        self.next_request += 1;
        let id = self.next_request;
        let (_, text) = rules::describe(&event.tool_name, &event.tool_input);
        let session = self.entry(agent, &event.session_id, &event.cwd, now);
        if !pids.is_empty() {
            session.pids = pids.to_vec();
        }
        session.request = Some(Request { id, category, tool: event.tool_name.clone(), text, asked_at: now });
        session.state = State::Waiting;
        session.finished = None;
        session.updated = now;
        id
    }

    /// Closes request `id` (answered, timed out or abandoned); the session goes on working.
    pub fn resolve(&mut self, id: u64, now: i64) -> Option<&mut Session> {
        let session = self.list.iter_mut().find(|s| s.request.as_ref().is_some_and(|r| r.id == id))?;
        session.request = None;
        session.state = State::Working;
        session.updated = now;
        Some(session)
    }

    /// Drops finished sessions older than `keep` seconds and working ones silent for a day.
    /// True when something was dropped.
    pub fn prune(&mut self, now: i64, keep: i64) -> bool {
        let before = self.list.len();
        self.list.retain(|s| match s.finished {
            Some(at) => now - at < keep,
            None => s.request.is_some() || now - s.updated < 24 * 3600,
        });
        self.list.len() != before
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
                (Some(x), Some(y)) => x.asked_at.cmp(&y.asked_at),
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

fn rank(session: &Session) -> u8 {
    match session.state {
        State::Waiting => 0,
        State::Working => 1,
        State::Done => 2,
    }
}

/// Tokens a Claude Code transcript used: input, output and cache writes of each answer, counted
/// once per message (cache reads are re-sent context, not new work).
pub fn transcript_tokens(text: &str) -> u64 {
    let mut seen = BTreeSet::new();
    let mut total = 0;
    for line in text.lines() {
        if !line.contains("\"usage\"") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let message = &value["message"];
        let Some(usage) = message.get("usage") else { continue };
        if let Some(id) = message.get("id").and_then(|v| v.as_str())
            && !seen.insert(id.to_string())
        {
            continue;
        }
        let n = |key: &str| usage.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
        total += n("input_tokens") + n("output_tokens") + n("cache_creation_input_tokens");
    }
    total
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn event(kind: EventKind, session: &str) -> HookEvent {
        HookEvent { kind: Some(kind), session_id: session.into(), cwd: r"C:\code\zuno".into(), ..Default::default() }
    }

    #[test]
    fn a_session_follows_its_events() {
        let mut sessions = Sessions::default();
        let mut prompt = event(EventKind::UserPromptSubmit, "s1");
        prompt.prompt = "\nWidget registry refactor\nmore detail".into();
        assert_eq!(sessions.apply(Agent::Claude, &prompt, &[7, 8], 100), Change::Updated);
        let s = sessions.get(Agent::Claude, "s1").unwrap();
        assert_eq!(
            (s.title.as_str(), s.project.as_str(), s.state),
            ("Widget registry refactor", "zuno", State::Working)
        );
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
        assert_eq!((s.state, s.finished, s.title.as_str()), (State::Working, None, "Widget registry refactor"));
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
        let id = sessions.ask(Agent::Claude, &request, Category::Network, &[], 10);
        let (session, asked) = sessions.first_request().unwrap();
        assert_eq!(
            (session.state, asked.text.as_str(), asked.category),
            (State::Waiting, "git push", Category::Network)
        );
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
        sessions.apply(Agent::Codex, &event(EventKind::SessionStart, "old"), &[], 2);
        sessions.apply(Agent::Claude, &event(EventKind::SessionStart, "new"), &[], 3);
        sessions.ask(Agent::Claude, &event(EventKind::PermissionRequest, "wait"), Category::EditFiles, &[], 4);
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
    fn titles_skip_markup_and_shorten() {
        assert_eq!(title_of("<command-name>x</command-name>\nFix it"), Some("Fix it".into()));
        assert_eq!(title_of("   \n "), None);
        let long = "a".repeat(80);
        assert_eq!(title_of(&long).unwrap().chars().count(), TITLE_MAX + 1);
    }

    #[test]
    fn transcript_tokens_count_each_message_once() {
        let line = r#"{"type":"assistant","message":{"id":"m1","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":900,"cache_creation_input_tokens":20}}}"#;
        let other = r#"{"type":"assistant","message":{"id":"m2","usage":{"input_tokens":1,"output_tokens":1}}}"#;
        let text = format!("{line}\n{line}\n{other}\nnot json \"usage\"");
        assert_eq!(transcript_tokens(&text), 37);
    }
}
