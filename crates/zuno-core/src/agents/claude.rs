//! Claude Code sessions, read-only: the list it keeps of the ones that are open
//! (`~/.claude/sessions/<pid>.json`: process, state, name) and their transcripts
//! (`~/.claude/projects/<folder>/<session>.jsonl`: what they did). Neither format is documented,
//! so unknown lines and fields are ignored.

use std::{
    collections::{BTreeSet, HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash as _, Hasher as _},
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::Value;

use super::{
    Agent,
    process::{self, Processes},
    rules::{self, Doing},
    sessions::{self, Session, Sessions, State},
    tail::Tail,
};
use crate::net::time::parse_iso8601;

/// Its list can say that a turn is over a moment before the transcript has the last lines, which tell
/// whether the user stopped it. They are waited for this long (seconds).
const SETTLE: i64 = 2;

/// Without a session list or hooks, silence is not proof of completion.
const ACTIVE_FOR: i64 = 5 * 60;
const MAX_LOGS: usize = 16;
const INITIAL_BYTES: u64 = 1 << 20;

#[derive(Default)]
struct Unlisted {
    tail: Tail,
    transcript: Transcript,
    cwd: String,
}

/// Claude Code's folder (`CLAUDE_CONFIG_DIR` relocates it).
pub fn root() -> Option<PathBuf> {
    match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => super::home().map(|home| home.join(".claude")),
    }
}

/// An open session, as Claude Code lists it. Times are Unix milliseconds.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Open {
    pid: u32,
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    started_at: i64,
    /// The process's start as a Windows file time, to tell it from a later one with its number.
    proc_start: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    status: String,
    status_updated_at: Option<i64>,
}

impl Open {
    fn alive(&self) -> bool {
        let start = self.proc_start.as_ref().and_then(|start| start.parse().ok()).map(process::unix_of);
        process::alive(self.pid, start.unwrap_or(self.started_at / 1000))
    }
}

/// What a session's transcripts said so far.
#[derive(Default)]
struct Transcript {
    path: PathBuf,
    /// The session's own log and those of its sub-agents.
    logs: HashMap<PathBuf, Tail>,
    title: Option<String>,
    model: String,
    /// Tokens of each answer (its lines repeat them), by the hash of its id.
    answers: HashMap<u64, u64>,
    added: u32,
    removed: u32,
    files: BTreeSet<String>,
    doing: Option<(Doing, String)>,
    asking: bool,
    /// The last thing in it is the user stopping the turn.
    stopped: bool,
    /// The last thing in it is the end of an answer.
    answered: bool,
    at: i64,
    /// When the user last asked for something.
    turn: i64,
}

#[derive(Default)]
pub struct Reader {
    transcripts: HashMap<String, Transcript>,
    /// The open sessions of the last read, with their processes.
    open: HashMap<String, (Session, Vec<u32>)>,
    settling: bool,
    unlisted: HashMap<PathBuf, Unlisted>,
    candidates: Vec<PathBuf>,
    searched: Option<i64>,
}

/// The folder where Claude Code lists its open sessions: written as each one starts and ends a turn.
pub fn list_folder() -> Option<PathBuf> {
    Some(root()?.join("sessions"))
}

impl Reader {
    /// Include newly active logs outside the current candidate list on the next read.
    pub fn rediscover(&mut self) {
        self.searched = None;
    }

    /// The sessions as their files tell them now. One that was open and is not listed any more
    /// ended at `now`. `hooked` are the sessions known from hooks: older versions keep no list,
    /// so theirs are followed by their transcript.
    pub fn read(&mut self, root: &Path, hooked: &[Session], now: i64) -> Sessions {
        let mut found = Sessions::default();
        let mut seen = HashSet::new();
        let mut processes = None;
        self.settling = false;
        let mut before = std::mem::take(&mut self.open);
        for open in open_sessions(root) {
            if !seen.insert(open.session_id.clone()) {
                continue;
            }
            let id = open.session_id.clone();
            let transcript = self.transcripts.entry(id.clone()).or_default();
            transcript.follow(&root.join("projects"), &id);
            let mut session = transcript.session(&open);
            let known = before.remove(&id);
            if let Some((last, pids)) = &known
                && last.state != State::Done
                && session.state == State::Done
            {
                if pids.first() != Some(&open.pid) {
                    // Closed in the middle of a turn and opened again.
                    session.interrupted = true;
                } else if !transcript.answered && !transcript.stopped && now - session.updated < SETTLE {
                    session = last.clone();
                    self.settling = true;
                }
            }
            session.pids = match known {
                Some((_, pids)) if pids.first() == Some(&open.pid) => pids,
                _ => {
                    let mut chain = vec![open.pid];
                    chain.extend(processes.get_or_insert_with(Processes::snapshot).ancestors(open.pid));
                    chain
                }
            };
            if session.state != State::Done && !open.alive() {
                session.interrupt(session.updated);
            }
            self.open.insert(id, (session.clone(), session.pids.clone()));
            found.push(session);
        }
        for (id, (mut session, pids)) in before {
            if session.state != State::Done {
                session.interrupt(now);
            }
            // Kept while the list may show it: the end is told once, with the same time.
            if session.finished.is_some_and(|at| now - at < 3600) {
                found.push(session.clone());
                self.open.insert(id.clone(), (session, pids));
                seen.insert(id);
            }
        }
        for known in hooked.iter().filter(|s| s.agent == Agent::Claude && !s.transcript.is_empty()) {
            if !seen.insert(known.id.clone()) {
                continue;
            }
            let transcript = self.transcripts.entry(known.id.clone()).or_default();
            transcript.path = PathBuf::from(&known.transcript);
            transcript.follow(&root.join("projects"), &known.id);
            let mut session = known.clone();
            transcript.fill(&mut session, "");
            // Only its hooks tell the state.
            session.updated -= 1;
            session.finished = None;
            found.push(session);
        }
        self.transcripts.retain(|id, _| seen.contains(id));
        self.read_unlisted(&root.join("projects"), now, seen, &mut found);
        found
    }

    /// Some clients write project logs without registering a PID. Only look at top-level logs,
    /// never the subagent trees. Keep following known logs between directory scans.
    fn read_unlisted(&mut self, projects: &Path, now: i64, mut seen: HashSet<String>, found: &mut Sessions) {
        if self.searched.is_none_or(|last| now - last >= 4) {
            self.searched = Some(now);
            let folders = std::fs::read_dir(projects).into_iter().flatten().flatten();
            let mut logs = Vec::new();
            for folder in folders.filter(|f| f.file_type().is_ok_and(|t| t.is_dir())) {
                for entry in std::fs::read_dir(folder.path()).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.extension().is_none_or(|e| e != "jsonl") {
                        continue;
                    }
                    let Ok(changed) = entry.metadata().and_then(|m| m.modified()) else { continue };
                    let Ok(stamp) = changed.duration_since(std::time::UNIX_EPOCH) else { continue };
                    if stamp.as_secs() as i64 >= now - ACTIVE_FOR - 30 {
                        logs.push((changed, path));
                    }
                }
            }
            logs.sort_unstable_by(|a, b| b.cmp(a));
            self.candidates = logs.into_iter().take(MAX_LOGS).map(|(_, path)| path).collect();
            self.unlisted.retain(|path, _| self.candidates.contains(path));
        }
        for path in &self.candidates {
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            if seen.contains(id) {
                self.unlisted.remove(path);
                continue;
            }
            let log = match self.unlisted.entry(path.clone()) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let Some(tail) = Tail::recent(path, INITIAL_BYTES) else { continue };
                    e.insert(Unlisted { tail, ..Unlisted::default() })
                }
            };
            let Unlisted { tail, transcript, cwd } = log;
            if !tail.read(path, |line| transcript.parse(line, true, Some((id, cwd)))) {
                self.unlisted.remove(path);
                continue;
            }
            if transcript.at <= 0 || transcript.at > now + 5 || now - transcript.at > ACTIVE_FOR + 30 {
                continue;
            }
            if !seen.insert(id.to_owned()) {
                continue;
            }
            let started = if transcript.turn > 0 { transcript.turn } else { transcript.at };
            let mut session = Session::new(Agent::Claude, id, cwd, started);
            session.updated = transcript.at;
            transcript.fill(&mut session, "");
            if transcript.stopped || (!transcript.answered && now - transcript.at > ACTIVE_FOR) {
                session.interrupt(transcript.at);
            } else if transcript.answered {
                // An answer without a prompt in the bounded tail may be historical.
                if transcript.turn == 0 {
                    session.rest(transcript.at);
                } else {
                    session.finish(transcript.at);
                }
            } else {
                if transcript.asking {
                    session.state = State::Waiting;
                }
                session.doing = transcript.doing.clone().map(|(doing, text)| (doing, sessions::relative(&text, cwd)));
            }
            found.push(session);
        }
    }

    /// Whether the last read left a turn that ended waiting for its last lines: read again soon.
    pub fn settling(&self) -> bool {
        self.settling
    }
}

fn open_sessions(root: &Path) -> Vec<Open> {
    let Ok(entries) = std::fs::read_dir(root.join("sessions")) else { return Vec::new() };
    let mut list: Vec<Open> = entries
        .flatten()
        .map(|entry| entry.path())
        // Only `<pid>.json`: the folder also holds files that are nobody else's business.
        .filter(|path| {
            path.extension().is_some_and(|e| e == "json")
                && path.file_stem().is_some_and(|name| name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|path| serde_json::from_slice(&std::fs::read(path).ok()?).ok())
        .collect();
    // A resumed session may be listed by its old process too.
    list.sort_by_key(|open| std::cmp::Reverse(open.started_at));
    list
}

impl Transcript {
    /// Reads what was appended to the session's logs.
    fn follow(&mut self, projects: &Path, id: &str) {
        if !self.path.is_file() {
            let Some(path) = find(projects, id) else { return };
            *self = Self { path, ..Self::default() };
        }
        let folder = self.path.with_extension("").join("subagents");
        let helpers = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let logs: Vec<PathBuf> = helpers.filter(|path| path.extension().is_some_and(|e| e == "jsonl")).collect();
        for path in std::iter::once(self.path.clone()).chain(logs) {
            let own = path == self.path;
            let mut tail = self.logs.remove(&path).unwrap_or_default();
            if !tail.read(&path, |line| self.line(line, own)) {
                // Rewritten: everything it said is read again.
                *self = Self { path: std::mem::take(&mut self.path), ..Self::default() };
                return;
            }
            self.logs.insert(path, tail);
        }
    }

    /// `own`: a line of the session itself, not of one of its sub-agents.
    fn line(&mut self, text: &str, own: bool) {
        self.parse(text, own, None);
    }

    fn parse(&mut self, text: &str, own: bool, unlisted: Option<(&str, &mut String)>) {
        // The kind comes after a few short fields; most lines are of no interest and some are huge.
        let relevant = ["\"assistant\"", "\"user\"", "\"custom-title\""].iter().any(|kind| text.contains(kind));
        let Some(value) = relevant.then(|| serde_json::from_str::<Value>(text).ok()).flatten() else { return };
        if let Some((id, cwd)) = unlisted {
            if value["sessionId"] != id || value["isSidechain"] == true {
                return;
            }
            if let Some(dir) = value["cwd"].as_str() {
                *cwd = dir.to_owned();
            }
        }
        let at = value["timestamp"].as_str().and_then(parse_iso8601).unwrap_or(0);
        match value["type"].as_str() {
            Some("custom-title") if own => {
                self.title = value["customTitle"].as_str().and_then(sessions::title_of);
            }
            Some("assistant") => {
                self.answer(&value["message"]);
                if own {
                    self.stopped = false;
                    self.answered = value["message"]["stop_reason"].as_str().is_some_and(|reason| reason != "tool_use");
                    self.at = self.at.max(at);
                    self.act(&value["message"]);
                }
            }
            Some("user") => {
                self.changed(&value["toolUseResult"]);
                if own && value["isMeta"] != true && value["isCompactSummary"] != true {
                    self.at = self.at.max(at);
                    self.said(&value["message"]["content"], value["isSidechain"] == true, at);
                }
            }
            _ => {}
        }
    }

    /// Input, output and cache writes of an answer (cache reads are re-sent context, not new work).
    fn answer(&mut self, message: &Value) {
        let (Some(id), Some(usage)) = (message["id"].as_str(), message.get("usage")) else { return };
        let n = |key: &str| usage[key].as_u64().unwrap_or(0);
        let tokens = n("input_tokens") + n("output_tokens") + n("cache_creation_input_tokens");
        let mut hasher = DefaultHasher::new();
        id.hash(&mut hasher);
        // The last of its lines carries the whole figure.
        self.answers.insert(hasher.finish(), tokens);
    }

    fn act(&mut self, message: &Value) {
        if let Some(model) = message["model"].as_str().filter(|model| !model.starts_with('<')) {
            self.model = model.to_string();
        }
        self.asking = false;
        for block in message["content"].as_array().into_iter().flatten() {
            self.asking = block["type"] == "tool_use" && block["name"] == "AskUserQuestion";
            self.doing = (block["type"] == "tool_use")
                .then(|| rules::describe(block["name"].as_str().unwrap_or_default(), &block["input"]));
        }
    }

    fn said(&mut self, content: &Value, sidechain: bool, at: i64) {
        if self.asking && content.as_array().is_some_and(|items| items.iter().any(|b| b["type"] == "tool_result")) {
            self.asking = false;
            self.doing = None;
        }
        let text = content.as_str().or_else(|| content[0]["text"].as_str());
        let Some(text) = text else { return };
        self.asking = false;
        self.stopped = text.starts_with("[Request interrupted by user");
        self.answered = false;
        self.doing = None;
        if !self.stopped && !sidechain {
            self.turn = at;
        }
    }

    /// Lines an edit added and removed, as Claude Code reports them with the tool's result.
    fn changed(&mut self, result: &Value) {
        let (Some(file), Some(patch)) = (result["filePath"].as_str(), result["structuredPatch"].as_array()) else {
            return;
        };
        self.files.insert(file.to_string());
        if patch.is_empty() && result["type"] == "create" {
            self.added += result["content"].as_str().map_or(0, |text| text.lines().count()) as u32;
        }
        for line in patch.iter().flat_map(|hunk| hunk["lines"].as_array().into_iter().flatten()) {
            match line.as_str().and_then(|line| line.bytes().next()) {
                Some(b'+') => self.added += 1,
                Some(b'-') => self.removed += 1,
                _ => {}
            }
        }
    }

    /// Writes what the transcript knows into `session`. `name`: how Claude Code calls it.
    fn fill(&self, session: &mut Session, name: &str) {
        session.set_title(self.title.as_deref().unwrap_or(name));
        session.model.clone_from(&self.model);
        session.transcript = self.path.to_string_lossy().into_owned();
        session.tokens = (!self.answers.is_empty()).then(|| self.answers.values().sum());
        (session.added, session.removed, session.files) = (self.added, self.removed, self.files.clone());
        if self.turn > 0 {
            session.turn = self.turn;
        }
    }

    fn session(&self, open: &Open) -> Session {
        let started = open.started_at / 1000;
        let mut session = Session::new(Agent::Claude, &open.session_id, &open.cwd, started);
        self.fill(&mut session, &open.name);
        let turned = open.status_updated_at.map_or(started, |at| at / 1000);
        match open.status.as_str() {
            "idle" => {
                // Opening a session, old or new, lists it as idle since that moment.
                if self.answered && self.turn >= started {
                    session.finish(turned);
                } else {
                    session.rest(turned);
                }
                session.interrupted = self.stopped;
            }
            status => {
                session.updated = turned.max(self.at);
                session.doing = self.doing.clone().map(|(doing, text)| (doing, sessions::relative(&text, &open.cwd)));
                if status == "waiting" {
                    session.state = State::Waiting;
                }
            }
        }
        session
    }
}

/// The transcript of session `id`: its folder is named after the project's, in a way that changed
/// between versions, so each one is asked.
fn find(projects: &Path, id: &str) -> Option<PathBuf> {
    let name = format!("{id}.jsonl");
    let folders = std::fs::read_dir(projects).ok()?.flatten();
    folders.map(|folder| folder.path().join(&name)).find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use serde_json::json;

    use super::*;
    use crate::fsutil::TempDir;

    struct Fixture(TempDir);

    impl Fixture {
        fn new(tag: &str) -> Self {
            let dir = TempDir::new(tag);
            std::fs::create_dir_all(dir.0.join("sessions")).unwrap();
            std::fs::create_dir_all(dir.0.join("projects/C--w-demo")).unwrap();
            Self(dir)
        }

        fn list(&self, pid: u32, id: &str, status: &str, since: i64) {
            let now = crate::agents::unix_now();
            let open = json!({ "pid": pid, "sessionId": id, "cwd": "C:\\w\\demo", "startedAt": now * 1000,
                "name": "", "status": status, "statusUpdatedAt": since * 1000 });
            std::fs::write(self.0.0.join(format!("sessions/{pid}.json")), open.to_string()).unwrap();
        }

        fn say(&self, log: &str, lines: &[Value]) {
            let path = self.0.0.join("projects/C--w-demo").join(log);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
            for line in lines {
                writeln!(file, "{line}").unwrap();
            }
        }
    }

    fn iso(at: i64) -> String {
        let (day, second) = (crate::net::time::date_of(at.div_euclid(86_400)), at.rem_euclid(86_400));
        let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
        format!("{:04}-{:02}-{:02}T{hour:02}:{minute:02}:{second:02}Z", day.year, day.month, day.day)
    }

    fn user(text: &str) -> Value {
        json!({ "type": "user", "timestamp": "2026-12-20T10:00:00Z", "message": { "role": "user", "content": text } })
    }

    fn answer(id: &str, output: u64, content: Value) -> Value {
        json!({ "type": "assistant", "timestamp": "2026-12-20T10:00:05Z", "message": { "id": id,
            "model": "claude-opus-5-6", "content": [content], "usage": { "input_tokens": 10,
            "output_tokens": output, "cache_read_input_tokens": 900, "cache_creation_input_tokens": 20 } } })
    }

    #[test]
    fn unlisted_activity_is_followed_once_and_silence_is_not_a_completion() {
        let files = Fixture::new("claude-unlisted");
        let now = crate::agents::unix_now();
        let message = |id: &str, mut line: Value, at: i64| {
            line["sessionId"] = json!(id);
            line["timestamp"] = json!(iso(at));
            line["cwd"] = json!("C:\\w\\demo");
            line
        };
        let prompt = |id, at| message(id, user("Go"), at);
        files.say("a.jsonl", &[prompt("a", now)]);
        files.say("b.jsonl", &[prompt("b", now)]);
        files.say("old.jsonl", &[prompt("old", now - 3600)]);
        files.say("side.jsonl", &[json!({"type":"user","sessionId":"side","timestamp":iso(now),"isSidechain":true})]);
        files.say("b/subagents/nested.jsonl", &[prompt("nested", now)]);
        let mut reader = Reader::default();
        let mut sessions = reader.read(&files.0.0, &[], now);
        assert_eq!(sessions.all().len(), 2);
        assert_eq!(sessions.get(Agent::Claude, "a").unwrap().project, "demo");

        files.say("new.jsonl", &[prompt("new", now)]);
        reader.rediscover();
        assert!(reader.read(&files.0.0, sessions.all(), now).get(Agent::Claude, "new").is_some());

        let mut end = answer("m1", 5, json!({"type":"text"}));
        end["message"]["stop_reason"] = json!("end_turn");
        files.say("a.jsonl", &[message("a", end, now + 1)]);
        let found = reader.read(&files.0.0, sessions.all(), now + 1);
        assert_eq!(sessions.merge(&found, Agent::Claude, Some(now)), ["a"]);
        assert!(sessions.merge(&found, Agent::Claude, Some(now)).is_empty());
        let stale = reader.read(&files.0.0, sessions.all(), now + ACTIVE_FOR + 1);
        assert!(sessions.merge(&stale, Agent::Claude, Some(now)).is_empty());
        assert!(sessions.get(Agent::Claude, "b").unwrap().interrupted);
        assert!(!sessions.get(Agent::Claude, "a").unwrap().interrupted);
    }

    #[test]
    fn unlisted_questions_return_to_work_on_tool_result() {
        let files = Fixture::new("claude-questions");
        let now = crate::agents::unix_now();
        let mut line = answer(
            "m",
            2,
            json!({"type":"tool_use","name":"AskUserQuestion","input":{"questions":[{"question":"Which?"}]}}),
        );
        line["sessionId"] = json!("q");
        line["timestamp"] = json!(iso(now));
        files.say("q.jsonl", &[line]);
        let mut reader = Reader::default();
        let found = reader.read(&files.0.0, &[], now);
        assert_eq!(found.all()[0].state, State::Waiting);
        files.say("q.jsonl", &[json!({"sessionId":"q","timestamp":iso(now+1),"type":"user","message":{"content":[{"type":"tool_result"}]}})]);
        assert_eq!(reader.read(&files.0.0, &[], now + 1).all()[0].state, State::Working);
    }

    #[test]
    fn a_registered_session_supersedes_its_recent_log() {
        let files = Fixture::new("claude-listed");
        let now = crate::agents::unix_now();
        files.say("s.jsonl", &[json!({"type":"user","sessionId":"s","timestamp":iso(now),"message":{"content":"Go"}})]);
        files.list(std::process::id(), "s", "waiting", now);
        let found = Reader::default().read(&files.0.0, &[], now);
        assert_eq!(found.all().len(), 1);
        assert_eq!(found.all()[0].state, State::Waiting);
    }

    #[test]
    fn an_open_session_shows_without_hooks() {
        let files = Fixture::new("claude-open");
        let me = std::process::id();
        files.list(me, "s1", "busy", 1_000);
        std::fs::write(files.0.0.join("sessions/7.token.json"), "{}").unwrap();
        files.say(
            "s1.jsonl",
            &[
                json!({ "type": "user", "isMeta": true, "message": { "content": "Caveat" } }),
                user("<command-name>/clear</command-name>"),
                user("Fix the parser\nplease"),
                answer("m1", 5, json!({ "type": "text", "text": "ok" })),
                answer(
                    "m1",
                    8,
                    json!({ "type": "tool_use", "name": "Edit", "input": { "file_path": "C:\\w\\demo\\src\\a.rs" } }),
                ),
            ],
        );
        let mut reader = Reader::default();
        let found = reader.read(&files.0.0, &[], 2_000);
        let s = found.get(Agent::Claude, "s1").unwrap();
        assert_eq!((s.title.as_str(), s.project.as_str(), s.model.as_str()), ("demo", "demo", "claude-opus-5-6"));
        assert_eq!((s.state, s.doing.clone()), (State::Working, Some((Doing::Edit, "src/a.rs".into()))));
        assert_eq!((s.tokens, s.pids[0]), (Some(38), me));

        // The edit's result, a sub-agent's work and the end of the turn.
        let patch = json!([{ "lines": [" same", "+new", "+more", "-old"] }]);
        files.say(
            "s1.jsonl",
            &[json!({ "type": "user", "message": { "content": [{ "type": "tool_result" }] },
            "toolUseResult": { "filePath": "a.rs", "structuredPatch": patch } })],
        );
        files.say("s1/subagents/agent-1.jsonl", &[user("Look around"), answer("h1", 1, json!({ "type": "text" }))]);
        files.list(me, "s1", "idle", 1_500);
        let found = reader.read(&files.0.0, &[], 2_000);
        let s = found.get(Agent::Claude, "s1").unwrap();
        assert_eq!((s.added, s.removed, s.files.len(), s.tokens), (2, 1, 1, Some(38 + 31)));
        assert_eq!((s.state, s.finished, s.interrupted), (State::Done, Some(1_500), false));
        assert_eq!(s.title, "demo");
        for name in ["Parser", "Parser cleanup"] {
            files.say("s1.jsonl", &[json!({"type":"custom-title", "customTitle":name})]);
            let found = reader.read(&files.0.0, &[], 2_000);
            assert_eq!(found.get(Agent::Claude, "s1").unwrap().title, name);
        }
    }

    fn end(at: &str) -> Value {
        json!({ "type": "assistant", "timestamp": at, "message": { "id": "end", "stop_reason": "end_turn",
            "content": [{ "type": "text", "text": "Done" }] } })
    }

    #[test]
    fn opening_an_old_session_is_no_end_and_going_on_with_it_is() {
        let files = Fixture::new("claude-reopened");
        let me = std::process::id();
        let mut reader = Reader::default();
        let mut sessions = Sessions::default();
        let mut read = |now: i64| {
            let found = reader.read(&files.0.0, &[], now);
            let ended = sessions.merge(&found, Agent::Claude, Some(now - 1));
            (ended, reader.settling())
        };
        let now = crate::agents::unix_now();
        files.say("s1.jsonl", &[user("Fix it"), end("2026-12-20T10:01:00Z")]);
        files.list(me, "s1", "idle", now);
        assert_eq!(read(now), (vec![], false));
        // A new prompt, then its end.
        files.list(me, "s1", "busy", now + 10);
        assert_eq!(read(now + 10), (vec![], false));
        let mut prompt = user("Now the tests");
        prompt["timestamp"] = json!(iso(now + 10));
        files.say("s1.jsonl", &[prompt.clone()]);
        files.list(me, "s1", "idle", now + 20);
        // The list is ahead of the transcript: how it ended is not known yet.
        assert_eq!(read(now + 20), (vec![], true));
        files.say("s1.jsonl", &[end(&iso(now + 20))]);
        assert_eq!(read(now + 20), (vec!["s1".to_string()], false));
        assert_eq!(read(now + 21), (vec![], false));
        // Stopped by the user: the transcript tells a moment later.
        files.list(me, "s1", "busy", now + 30);
        read(now + 30);
        files.say("s1.jsonl", &[prompt.clone()]);
        files.list(me, "s1", "idle", now + 40);
        assert_eq!(read(now + 40), (vec![], true));
        files.say("s1.jsonl", &[user("[Request interrupted by user]")]);
        assert_eq!(read(now + 40), (vec![], false));
        // One that never tells is taken as ended.
        files.list(me, "s1", "busy", now + 50);
        read(now + 50);
        files.say("s1.jsonl", &[prompt]);
        files.list(me, "s1", "idle", now + 60);
        assert_eq!(read(now + 60), (vec![], true));
        assert_eq!(read(now + 62), (vec!["s1".to_string()], false));
        assert_eq!(read(now + 63), (vec![], false));
    }

    #[test]
    fn a_session_known_from_its_hooks_is_followed_by_its_transcript() {
        let files = Fixture::new("claude-hooked");
        files.say("old.jsonl", &[user("Rename it"), answer("m1", 5, json!({ "type": "text" }))]);
        let mut hooked = Session::new(Agent::Claude, "old", "C:\\w\\demo", 1_000);
        hooked.transcript = files.0.0.join("projects/C--w-demo/old.jsonl").to_string_lossy().into_owned();
        let mut sessions = Sessions::default();
        sessions.push(hooked);
        let found = Reader::default().read(&files.0.0, sessions.all(), 1_100);
        assert!(sessions.merge(&found, Agent::Claude, Some(0)).is_empty());
        let s = sessions.get(Agent::Claude, "old").unwrap();
        assert_eq!((s.title.as_str(), s.tokens, s.state, s.updated), ("demo", Some(35), State::Working, 1_000));
    }

    #[test]
    fn a_stopped_turn_and_a_closed_agent_are_interrupted() {
        let files = Fixture::new("claude-gone");
        let me = std::process::id();
        files.list(me, "stopped", "idle", 1_000);
        files.say("stopped.jsonl", &[user("Go"), user("[Request interrupted by user]")]);
        // No process has this number: Windows only gives multiples of four.
        files.list(3, "killed", "busy", 1_100);
        let mut reader = Reader::default();
        let found = reader.read(&files.0.0, &[], 2_000);
        assert!(found.get(Agent::Claude, "stopped").unwrap().interrupted);
        let killed = found.get(Agent::Claude, "killed").unwrap();
        assert_eq!((killed.state, killed.interrupted, killed.finished), (State::Done, true, Some(1_100)));

        // Closed in the middle of a turn: its file goes away. The end keeps its time.
        files.list(me, "stopped", "busy", 2_100);
        reader.read(&files.0.0, &[], 2_200);
        std::fs::remove_file(files.0.0.join(format!("sessions/{me}.json"))).unwrap();
        for now in [2_300, 2_400] {
            let found = reader.read(&files.0.0, &[], now);
            let closed = found.get(Agent::Claude, "stopped").unwrap();
            assert_eq!((closed.interrupted, closed.finished), (true, Some(2_300)));
        }
        assert!(reader.read(&files.0.0, &[], 9_000).all().iter().all(|s| s.id != "stopped"));
    }
}
