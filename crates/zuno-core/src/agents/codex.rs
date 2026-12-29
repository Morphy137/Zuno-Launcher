//! Codex sessions from its session files (`$CODEX_HOME/sessions/YYYY/MM/DD/rollout-*.jsonl`),
//! read-only. Each file is read from where the last read stopped; finished (compressed) logs are
//! skipped. The format is not documented, so unknown lines are ignored.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use serde_json::Value;

use super::{
    Agent,
    process::Processes,
    rules::{self, Doing},
    sessions::{Session, Sessions, State},
    tail::Tail,
};

/// Files untouched for this long are not opened.
const FRESH: Duration = Duration::from_secs(6 * 3600);
/// A turn's own time and its line's differ by more than this (seconds) in history copied to the log
/// of a session forked from another: the lines are dated again, the turns are not.
const COPIED: i64 = 5;
/// How often every folder is looked at, not only today's and yesterday's: a resumed session goes
/// on in its old file.
const LOOK_EVERYWHERE: Duration = Duration::from_secs(60);
/// The newest day folders that takes in.
const DAYS: usize = 60;
/// A working session silent for this long (seconds) is checked against the running programs.
const QUIET_FOR: i64 = 60;

/// `$CODEX_HOME/sessions`, `~/.codex/sessions` by default.
pub fn sessions_root() -> Option<PathBuf> {
    let home = match std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => super::home()?.join(".codex"),
    };
    Some(home.join("sessions"))
}

/// One log: a thread, which is a session or a sub-agent of one.
#[derive(Default)]
struct Thread {
    tail: Tail,
    session: Option<Session>,
    /// The session a sub-agent works for.
    root: Option<String>,
    /// The log lists what was done as items, so the patches in its calls are not counted too.
    items: bool,
    /// It names each response with its usage, so the running totals are not used.
    records: bool,
    waiting_call: Option<String>,
}

type Stamp = (u64, SystemTime);

#[derive(Default)]
struct Names {
    index: HashMap<String, String>,
    tail: Tail,
    database: HashMap<String, String>,
    stamp: Option<(Stamp, Option<Stamp>)>,
}

impl Names {
    fn get(&self, id: &str) -> Option<&String> {
        self.database.get(id).or_else(|| self.index.get(id))
    }

    fn refresh(&mut self, home: &Path) {
        let path = home.join("session_index.jsonl");
        if !self.tail.read(&path, |line| {
            let Ok(row) = serde_json::from_str::<Value>(line) else { return };
            if let (Some(id), Some(name)) = (row["id"].as_str(), row["thread_name"].as_str()) {
                self.index.insert(id.to_owned(), name.to_owned());
            }
        }) {
            self.index.clear();
        }

        let path = home.join("state_5.sqlite");
        let stamp = |path: &Path| {
            let metadata = path.metadata().ok()?;
            Some((metadata.len(), metadata.modified().ok()?))
        };
        let Some(db) = stamp(&path) else { return };
        let wal = stamp(&path.with_extension("sqlite-wal")).filter(|s| s.0 > 0);
        if self.stamp == Some((db, wal)) {
            return;
        }
        // Codex stores the first prompt in threads.title even for unnamed threads.
        let Ok(db_file) = crate::antigravity::open(&path, wal.is_some()) else { return };
        let Ok(mut names) = db_file.prepare("SELECT id, name FROM threads WHERE name IS NOT NULL AND name <> ''")
        else {
            return;
        };
        let Ok(rows) = names.query_map([], |row| Ok((row.get(0)?, row.get(1)?))) else { return };
        if let Ok(names) = rows.collect::<rusqlite::Result<_>>() {
            self.database = names;
            self.stamp = Some((db, wal));
        }
    }
}

/// Remembers how far each file was read.
#[derive(Default)]
pub struct Reader {
    threads: HashMap<PathBuf, Thread>,
    names: Names,
    looked: Option<Instant>,
    /// Files outside the newest folders that were still in use at the last full look.
    old: Vec<PathBuf>,
}

impl Reader {
    /// Include newly active logs outside the current candidate list on the next read.
    pub fn rediscover(&mut self) {
        self.looked = None;
    }

    /// The sessions as their files tell them now.
    pub fn read(&mut self, root: &Path, now: i64) -> Sessions {
        let files = self.recent_files(root);
        self.threads.retain(|path, _| files.contains(path));
        for path in files {
            let thread = self.threads.entry(path.clone()).or_default();
            let mut tail = std::mem::take(&mut thread.tail);
            if tail.read(&path, |line| thread.line(line, now)) {
                thread.tail = tail;
            } else {
                *thread = Thread::default();
            }
        }
        if !self.threads.is_empty()
            && let Some(home) = root.parent()
        {
            self.names.refresh(home);
        }
        let mut found = self.sessions();
        let quiet = |s: &Session| s.state != State::Done && now - s.updated > QUIET_FOR;
        if found.all().iter().any(quiet) && !Processes::snapshot().runs("codex.exe") {
            found.close(quiet);
        }
        found
    }

    /// The threads, each sub-agent's work added to its session.
    fn sessions(&self) -> Sessions {
        let mut found = Sessions::default();
        let (roots, helpers): (Vec<_>, Vec<_>) = self.threads.values().partition(|t| t.root.is_none());
        for session in roots.iter().filter_map(|t| t.session.as_ref()) {
            if found.get(Agent::Codex, &session.id).is_none() {
                let mut session = session.clone();
                if let Some(name) = self.names.get(&session.id) {
                    session.set_title(name);
                }
                found.push(session);
            }
        }
        for thread in helpers {
            let (Some(helper), Some(root)) = (&thread.session, &thread.root) else { continue };
            let Some(session) = found.get_mut(Agent::Codex, root) else { continue };
            session.add_diff(helper.added, helper.removed, helper.files.iter().cloned());
            if let Some(tokens) = helper.tokens {
                session.tokens = Some(session.tokens.unwrap_or(0) + tokens);
            }
            if session.state != State::Done && helper.state != State::Done {
                session.helpers += 1;
                session.updated = session.updated.max(helper.updated);
            }
        }
        found
    }

    /// Live `.jsonl` files changed in the last hours.
    fn recent_files(&mut self, root: &Path) -> Vec<PathBuf> {
        let mut days = day_folders(root);
        let everywhere = self.looked.is_none_or(|at| at.elapsed() >= LOOK_EVERYWHERE);
        let old = days.split_off(days.len().min(2));
        if everywhere {
            self.looked = Some(Instant::now());
            self.old = logs_in(&old);
        }
        let mut files = logs_in(&days);
        files.extend(self.old.iter().filter(|path| is_fresh(path)).cloned());
        files
    }
}

/// The day folders, newest first.
fn day_folders(root: &Path) -> Vec<PathBuf> {
    let dirs = |dir: &Path| -> Vec<PathBuf> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let mut list: Vec<PathBuf> =
            entries.filter(|e| e.file_type().is_ok_and(|kind| kind.is_dir())).map(|e| e.path()).collect();
        list.sort_by(|a, b| b.cmp(a));
        list
    };
    let years = dirs(root).into_iter();
    years.flat_map(|year| dirs(&year)).flat_map(|month| dirs(&month)).take(DAYS).collect()
}

fn logs_in(folders: &[PathBuf]) -> Vec<PathBuf> {
    let entries = folders.iter().flat_map(|dir| std::fs::read_dir(dir).into_iter().flatten().flatten());
    entries.map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jsonl") && is_fresh(p)).collect()
}

/// Asked of the file itself: its folder keeps the old time while Codex has it open.
fn is_fresh(path: &Path) -> bool {
    let changed = std::fs::metadata(path).and_then(|m| m.modified());
    changed.is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|age| age < FRESH) || at > SystemTime::now())
}

/// The kinds of line that say something about a session, named near the start of each one.
const KINDS: [&str; 7] = [
    "\"session_meta\"",
    "\"turn_context\"",
    "\"event_msg\"",
    "\"function_call\"",
    "\"function_call_output\"",
    "\"custom_tool_call\"",
    "\"token_usage_record\"",
];

impl Thread {
    fn line(&mut self, text: &str, now: i64) {
        let head = &text[..text.floor_char_boundary(300)];
        if !KINDS.iter().any(|kind| head.contains(kind)) {
            return;
        }
        if self.waiting_call.is_none() && head.contains("\"function_call_output\"") {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(text) else { return };
        let at = value["timestamp"].as_str().and_then(crate::net::time::parse_iso8601).unwrap_or(now);
        self.apply(&value, at);
    }

    fn apply(&mut self, value: &Value, now: i64) {
        let payload = &value["payload"];
        let kind = value["type"].as_str().unwrap_or_default();
        let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
        if kind == "session_meta" {
            // A forked log repeats its parent's header after its own.
            let id = text(payload, "id");
            if self.session.is_some() || id.is_empty() {
                return;
            }
            let spawn = &payload["source"]["subagent"];
            if !spawn.is_null() {
                let parent =
                    [&payload["session_id"], &spawn["thread_spawn"]["parent_thread_id"], &payload["parent_thread_id"]];
                self.root = parent.iter().filter_map(|v| v.as_str()).find(|root| *root != id).map(str::to_string);
            }
            let mut session = Session::new(Agent::Codex, &id, &text(payload, "cwd"), now);
            // Opened, not asked anything yet.
            session.rest(now);
            self.session = Some(session);
            return;
        }
        let Some(session) = self.session.as_mut() else { return };
        match (kind, payload["type"].as_str().unwrap_or_default()) {
            ("turn_context", _) => {
                session.set_cwd(&text(payload, "cwd"));
                session.model = text(payload, "model");
            }
            ("token_usage_record", _) => {
                // Copied from the thread this one was forked from.
                if payload["thread_id"].as_str().is_some_and(|thread| thread != session.id) {
                    return;
                }
                let before = if self.records { session.tokens.unwrap_or(0) } else { 0 };
                self.records = true;
                session.tokens = Some(before + new_tokens(&payload["usage"]));
            }
            ("event_msg", "token_count") if !self.records => {
                let total = new_tokens(&payload["info"]["total_token_usage"]);
                if total > 0 {
                    session.tokens = Some(total);
                }
            }
            ("event_msg", "user_message") => {
                session.work(now);
            }
            ("event_msg", "task_started" | "turn_started") => {
                session.work(now);
                session.turn = own_time(&payload["started_at"], now);
                session.doing = None;
            }
            ("event_msg", "task_complete" | "turn_complete") => {
                session.finish(own_time(&payload["completed_at"], now));
                session.updated = now;
                session.interrupted = !payload["error"].is_null();
            }
            ("event_msg", "turn_aborted") => session.interrupt(now),
            ("event_msg", "exec_command_begin") => {
                session.work(now);
                session.doing = Some(rules::describe("shell", payload));
            }
            ("event_msg", "item_completed") => {
                self.items = true;
                let item = &payload["item"];
                if item["type"] == "FileChange" {
                    for (file, change) in item["changes"].as_object().into_iter().flatten() {
                        let (added, removed) = match change["type"].as_str() {
                            Some("add") => (text(change, "content").lines().count() as u32, 0),
                            Some("delete") => (0, text(change, "content").lines().count() as u32),
                            _ => {
                                let (added, removed, _) = rules::patch_diff(&text(change, "unified_diff"));
                                (added, removed)
                            }
                        };
                        session.add_diff(added, removed, [file.clone()]);
                    }
                }
                if session.state != State::Done {
                    session.updated = now;
                }
            }
            ("response_item", "function_call_output") => {
                if self.waiting_call.as_deref().is_some_and(|id| payload["call_id"] == id) {
                    self.waiting_call = None;
                    if session.state == State::Waiting {
                        session.work(now);
                        session.doing = None;
                    }
                }
            }
            ("response_item", "function_call" | "custom_tool_call") => {
                let name = text(payload, "name");
                let input = match payload["arguments"].as_str() {
                    Some(arguments) => serde_json::from_str(arguments).unwrap_or(Value::Null),
                    None => serde_json::json!({ "input": text(payload, "input") }),
                };
                session.work(now);
                if name == "request_user_input"
                    && let Some(id) = payload["call_id"].as_str()
                    && let Some(question) = input["questions"][0]["question"].as_str()
                {
                    self.waiting_call = Some(id.to_owned());
                    session.state = State::Waiting;
                    session.doing = Some((Doing::Other, question.to_owned()));
                    return;
                }
                if name == "exec" {
                    if let Some(doing) = script_doing(&text(payload, "input")) {
                        session.doing = Some(doing);
                    }
                    return;
                }
                session.doing = Some(rules::describe(&name, &input));
                if !self.items {
                    let (added, removed, files) = rules::diff_of(&name, &input);
                    session.add_diff(added, removed, files);
                }
            }
            _ => {}
        }
    }
}

/// When a turn started or ended: its line's time, unless the line was copied.
fn own_time(at: &Value, line: i64) -> i64 {
    at.as_i64().filter(|at| (line - at).abs() > COPIED).unwrap_or(line)
}

/// Input and output tokens, without the context read again from the cache.
fn new_tokens(usage: &Value) -> u64 {
    let n = |key: &str| usage[key].as_u64().unwrap_or(0);
    n("input_tokens").saturating_sub(n("cached_input_tokens")) + n("output_tokens")
}

/// What a script Codex runs does: newer versions call their tools from a line of JavaScript
/// (`await tools.exec_command({cmd:"cargo test"})`).
fn script_doing(script: &str) -> Option<(Doing, String)> {
    let call = &script[script.find("tools.")? + "tools.".len()..];
    let name = &call[..call.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(call.len())];
    Some(match name {
        "exec_command" => {
            let command = call.find("cmd").and_then(|at| literal(&call[at + "cmd".len()..]))?;
            (Doing::Command, command.lines().find(|line| !line.trim().is_empty())?.trim().to_string())
        }
        // The command it writes to is still what it does.
        "write_stdin" => return None,
        "apply_patch" => {
            let (_, _, files) = rules::patch_diff(&script.replace("\\n", "\n"));
            (Doing::Edit, files.into_iter().next().unwrap_or_default())
        }
        "view_image" => {
            (Doing::Read, call.find("path").and_then(|at| literal(&call[at + "path".len()..])).unwrap_or_default())
        }
        name if name.starts_with("web") => (Doing::Web, String::new()),
        name => (Doing::Other, name.to_string()),
    })
}

/// The JavaScript string after `key` (`: "a \"b\""`), whatever its quotes.
fn literal(text: &str) -> Option<String> {
    let text = text.trim_start_matches(['"', '\'']).trim_start().strip_prefix(':')?.trim_start();
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let mut out = String::new();
    let mut chars = text[1..].chars();
    while let Some(c) = chars.next() {
        match c {
            c if c == quote => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => {}
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;
    use crate::fsutil::TempDir;

    fn thread(lines: &[&str]) -> Thread {
        let mut thread = Thread::default();
        for line in lines {
            thread.line(line, 10);
        }
        thread
    }

    struct Logs(TempDir);

    impl Logs {
        fn new(tag: &str) -> Self {
            Self(TempDir::new(tag))
        }

        /// Appends to a log of `day`, leaving the file open for the caller to keep.
        fn say(&self, day: &str, name: &str, lines: &[&str]) -> std::fs::File {
            let folder = self.0.0.join(day);
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join(format!("rollout-{name}.jsonl"));
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
            for line in lines {
                writeln!(file, "{line}").unwrap();
            }
            file
        }
    }

    #[test]
    fn native_question_waits_for_its_own_result() {
        let mut t = thread(&[r#"{"type":"session_meta","payload":{"id":"one"}}"#]);
        let args = serde_json::json!({"questions":[{"question":"Which option?"}]}).to_string();
        t.apply(
            &serde_json::json!({"type":"response_item","payload":{
                "type":"function_call","name":"request_user_input","call_id":"call","arguments":args
            }}),
            11,
        );
        for (id, expected) in [("other", State::Waiting), ("call", State::Working)] {
            t.line(
                &serde_json::json!({"type":"response_item","payload":{"type":"function_call_output","call_id":id}})
                    .to_string(),
                12,
            );
            let session = t.session.as_ref().unwrap();
            assert_eq!(session.state, expected);
            assert!(session.request.is_none());
        }
    }

    #[test]
    fn refreshes_thread_names_without_new_messages() {
        let dir = TempDir::new("codex-titles");
        let root = dir.0.join("sessions");
        let day = root.join("2026/01/01");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(
            day.join("rollout-test.jsonl"),
            concat!(
                "{\"type\":\"session_meta\",\"payload\":{\"id\":\"c1\",\"cwd\":\"/work/demo\"}}\n",
                "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"Prompt\"}}\n",
            ),
        )
        .unwrap();
        let db = rusqlite::Connection::open(dir.0.join("state_5.sqlite")).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE threads(id TEXT, name TEXT, title TEXT);
             INSERT INTO threads VALUES('c1',NULL,'Prompt');",
        )
        .unwrap();
        let mut reader = Reader::default();
        let mut title = || reader.read(&root, 10).get(Agent::Codex, "c1").unwrap().title.clone();
        assert_eq!(title(), "demo");
        std::fs::write(dir.0.join("session_index.jsonl"), "{\"id\":\"c1\",\"thread_name\":\"Indexed\"}\n").unwrap();
        assert_eq!(title(), "Indexed");
        for name in ["First", "Renamed"] {
            db.execute("UPDATE threads SET name=?", [name]).unwrap();
            assert_eq!(title(), name);
        }
    }

    #[test]
    fn an_old_log_builds_a_session() {
        let thread = thread(&[
            r#"{"type":"session_meta","payload":{"id":"c1","cwd":"C:\\code\\api-server"}}"#,
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"Billing endpoints\nplease"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"bash\",\"-lc\",\"cargo test\"]}"}}"#,
            r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","input":"*** Begin Patch\n*** Update File: a.rs\n-x\n+y\n+z\n*** End Patch"}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20}}}}"#,
            "not json",
        ]);
        let s = thread.session.unwrap();
        assert_eq!((s.title.as_str(), s.project.as_str()), ("api-server", "api-server"));
        assert_eq!(s.doing, Some((Doing::Edit, "a.rs".into())));
        assert_eq!((s.state, s.added, s.removed, s.tokens), (State::Working, 2, 1, Some(60)));
    }

    #[test]
    fn a_new_log_builds_a_session() {
        let mut thread = thread(&[
            r#"{"type":"session_meta","payload":{"id":"c1","session_id":"c1","cwd":"/w/site","source":"cli"}}"#,
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#,
            r#"{"type":"turn_context","payload":{"cwd":"/w/site","model":"gpt-6.1-terra"}}"#,
            r##"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"Add a sitemap"}]}}}"##,
            r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","input":"const r = await tools.apply_patch(\"*** Begin Patch\\n*** Update File: a.ts\\n+x\\n*** End Patch\")"}}"#,
            r#"{"type":"event_msg","payload":{"type":"item_completed","item":{"type":"FileChange","changes":{"a.ts":{"type":"update","unified_diff":"@@ -1 +1,2 @@\n-a\n+b\n+c\n"},"b.ts":{"type":"add","content":"1\n2\n3\n"}}}}}"#,
            r#"{"type":"token_usage_record","payload":{"thread_id":"c1","usage":{"input_tokens":50,"cached_input_tokens":40,"output_tokens":5}}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":50,"output_tokens":5}}}}"#,
            r#"{"type":"token_usage_record","payload":{"thread_id":"c1","usage":{"input_tokens":60,"cached_input_tokens":50,"output_tokens":5}}}"#,
            r#"{"type":"token_usage_record","payload":{"thread_id":"other","usage":{"input_tokens":999,"output_tokens":5}}}"#,
        ]);
        let s = thread.session.clone().unwrap();
        assert_eq!((s.title.as_str(), s.model.as_str(), s.state), ("site", "gpt-6.1-terra", State::Working));
        assert_eq!((s.added, s.removed, s.files.len(), s.tokens), (5, 1, 2, Some(30)));
        assert_eq!(s.doing, Some((Doing::Edit, "a.ts".into())));
        thread.line(r#"{"type":"event_msg","payload":{"type":"turn_aborted","reason":"interrupted"}}"#, 20);
        let s = thread.session.clone().unwrap();
        assert_eq!((s.state, s.interrupted, s.finished), (State::Done, true, Some(20)));
        thread.line(r#"{"type":"event_msg","payload":{"type":"task_started"}}"#, 30);
        thread.line(r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#, 40);
        let s = thread.session.unwrap();
        assert_eq!((s.interrupted, s.finished), (false, Some(40)));
    }

    #[test]
    fn scripts_tell_what_they_run() {
        let doing = |script: &str| script_doing(script);
        let command = |text: &str| Some((Doing::Command, text.to_string()));
        assert_eq!(
            doing(r#"const r = await tools.exec_command({cmd:"cargo test \"a b\"",yield:1})"#),
            command("cargo test \"a b\"")
        );
        assert_eq!(doing("text(await tools.exec_command({\"cmd\": `\nls -la\n`}))"), command("ls -la"));
        assert_eq!(doing("await Promise.all([tools.exec_command({cmd:'git status'})])"), command("git status"));
        assert_eq!(doing(r#"await tools.write_stdin({session_id:1,chars:""})"#), None);
        assert_eq!(doing(r#"await tools.web__run({q:"x"})"#), Some((Doing::Web, String::new())));
        assert_eq!(doing(r#"await tools.mcp__docs__find({})"#), Some((Doing::Other, "mcp__docs__find".into())));
        assert_eq!(doing("1 + 1"), None);
    }

    #[test]
    fn sub_agents_work_for_their_session() {
        let logs = Logs::new("codex-helpers");
        let usage = |thread: &str| {
            format!(
                r#"{{"type":"token_usage_record","payload":{{"thread_id":"{thread}","usage":{{"input_tokens":10,"output_tokens":1}}}}}}"#
            )
        };
        let root = r#"{"type":"session_meta","payload":{"id":"root","session_id":"root","cwd":"/w/site"}}"#;
        let started = r#"{"type":"event_msg","payload":{"type":"task_started"}}"#;
        logs.say("2026/12/12", "a", &[root, started, &usage("root")]);
        logs.say(
            "2026/12/12",
            "b",
            &[
                r#"{"type":"session_meta","payload":{"id":"child","session_id":"root","cwd":"/w/site","source":{"subagent":{"thread_spawn":{"parent_thread_id":"root"}}}}}"#,
                // The parent's header, copied when it was forked.
                root,
                started,
                &usage("child"),
            ],
        );
        logs.say(
            "2026/12/12",
            "c",
            &[
                r#"{"type":"session_meta","payload":{"id":"child2","session_id":"child2","parent_thread_id":"root","source":{"subagent":{}}}}"#,
                started,
                &usage("child2"),
            ],
        );
        let found = Reader::default().read(&logs.0.0, 1);
        assert_eq!(found.all().len(), 1);
        let s = found.get(Agent::Codex, "root").unwrap();
        assert_eq!((s.helpers, s.tokens, s.state), (2, Some(33), State::Working));
    }

    #[test]
    fn logs_are_followed_while_codex_writes_them() {
        let logs = Logs::new("codex-live");
        let mut reader = Reader::default();
        assert!(reader.read(&logs.0.0, 1).all().is_empty());
        let meta = r#"{"timestamp":"2026-12-12T10:00:00Z","type":"session_meta","payload":{"id":"s","cwd":"/w/site"}}"#;
        let mut file = logs.say("2026/12/12", "x", &[meta]);
        assert_eq!(reader.read(&logs.0.0, 2).get(Agent::Codex, "s").unwrap().state, State::Done);
        // The cut line is completed by the next write.
        write!(file, r#"{{"timestamp":"2026-12-12T10:01:00Z","type":"event_msg","#).unwrap();
        reader.read(&logs.0.0, 3);
        writeln!(file, r#""payload":{{"type":"task_started"}}}}"#).unwrap();
        writeln!(
            file,
            r#"{{"timestamp":"2026-12-12T10:02:00Z","type":"event_msg","payload":{{"type":"task_complete"}}}}"#
        )
        .unwrap();
        let found = reader.read(&logs.0.0, 4);
        let s = found.get(Agent::Codex, "s").unwrap();
        let ended = crate::net::time::parse_iso8601("2026-12-12T10:02:00Z");
        assert_eq!((s.state, s.finished, s.interrupted), (State::Done, ended, false));
        drop(file);
        // A log written again from the start is read again.
        std::fs::write(logs.0.0.join("2026/12/12/rollout-x.jsonl"), "").unwrap();
        assert!(reader.read(&logs.0.0, 5).all().is_empty());
        logs.say("2026/12/12", "x", &[meta]);
        assert_eq!(reader.read(&logs.0.0, 6).all().len(), 1);
    }

    /// A session forked from another starts with a copy of its log, every line dated now.
    #[test]
    fn copied_history_is_no_end_and_the_new_turn_is() {
        let logs = Logs::new("codex-forked");
        let mut reader = Reader::default();
        let mut sessions = Sessions::default();
        let t0 = crate::net::time::parse_iso8601("2026-12-12T10:00:00Z").unwrap();
        let mut read = |now: i64| sessions.merge(&reader.read(&logs.0.0, now), Agent::Codex, Some(now - 1));
        let line = |second: u32, payload: Value| {
            serde_json::json!({ "timestamp": format!("2026-12-12T10:00:{second:02}Z"), "type": "event_msg",
                "payload": payload })
            .to_string()
        };
        let meta = r#"{"timestamp":"2026-12-12T10:00:00Z","type":"session_meta","payload":{"id":"s","cwd":"/w/site"}}"#;
        let began = line(0, serde_json::json!({ "type": "task_started", "started_at": t0 - 900 }));
        let ended = line(0, serde_json::json!({ "type": "task_complete", "completed_at": t0 - 800 }));
        // Only opened, then half of the copy, then the rest.
        for part in [meta, &began, &ended] {
            logs.say("2026/12/12", "f", &[part]);
            assert!(read(t0).is_empty(), "{part}");
        }
        logs.say("2026/12/12", "f", &[&line(5, serde_json::json!({ "type": "task_started", "started_at": t0 + 5 }))]);
        assert!(read(t0 + 5).is_empty());
        logs.say(
            "2026/12/12",
            "f",
            &[&line(9, serde_json::json!({ "type": "task_complete", "completed_at": t0 + 9 }))],
        );
        assert_eq!(read(t0 + 9), ["s"]);
        assert!(read(t0 + 10).is_empty());
        // A whole turn between two reads.
        let turn = [
            line(11, serde_json::json!({ "type": "task_started" })),
            line(12, serde_json::json!({ "type": "task_complete" })),
        ];
        logs.say("2026/12/12", "f", &[&turn[0], &turn[1]]);
        assert_eq!(read(t0 + 12), ["s"]);
    }

    #[test]
    fn a_resumed_session_goes_on_in_its_old_folder() {
        let logs = Logs::new("codex-resumed");
        for (day, id) in [("2026/10/01", "old"), ("2026/12/11", "b"), ("2026/12/12", "c")] {
            logs.say(day, id, &[&format!(r#"{{"type":"session_meta","payload":{{"id":"{id}","cwd":"/w"}}}}"#)]);
        }
        let mut reader = Reader::default();
        assert_eq!(reader.read(&logs.0.0, 1).all().len(), 3);
        assert_eq!(reader.read(&logs.0.0, 2).all().len(), 3);
        logs.say("2026/10/01", "resumed", &[r#"{"type":"session_meta","payload":{"id":"resumed"}}"#]);
        assert_eq!(reader.read(&logs.0.0, 3).all().len(), 3);
        reader.rediscover();
        assert!(reader.read(&logs.0.0, 4).get(Agent::Codex, "resumed").is_some());
    }
}
