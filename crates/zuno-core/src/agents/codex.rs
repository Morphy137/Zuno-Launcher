//! Codex sessions from its session files (`$CODEX_HOME/sessions/YYYY/MM/DD/rollout-*.jsonl`),
//! read-only. Each file is read from where the last scan stopped; only the two newest day folders
//! are looked at, and finished (compressed) logs are skipped. The format is not documented, so
//! unknown lines are ignored.

use std::{
    collections::HashMap,
    io::{Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde_json::Value;

use super::{
    Agent,
    rules,
    sessions::Sessions,
};

/// Files untouched for this long are not opened.
const FRESH_SECS: u64 = 6 * 3600;

/// `$CODEX_HOME/sessions`, `~/.codex/sessions` by default.
pub fn sessions_root() -> Option<PathBuf> {
    let home = match std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => super::home()?.join(".codex"),
    };
    Some(home.join("sessions"))
}

#[derive(Default)]
struct File {
    offset: u64,
    /// The session id from the file's `session_meta`.
    id: Option<String>,
    /// A line cut at the end of the last read.
    partial: String,
}

/// Remembers how far each file was read.
#[derive(Default)]
pub struct Reader {
    files: HashMap<PathBuf, File>,
}

impl Reader {
    /// Reads what was appended under `root` into `sessions`; returns the sessions that finished.
    pub fn scan(&mut self, root: &Path, sessions: &mut Sessions, now: i64) -> Vec<String> {
        let mut finished = Vec::new();
        for path in recent_files(root) {
            let file = self.files.entry(path.clone()).or_default();
            let Some(text) = read_from(&path, &mut file.offset) else { continue };
            let text = std::mem::take(&mut file.partial) + &text;
            let (complete, rest) = match text.rfind('\n') {
                Some(end) => text.split_at(end + 1),
                None => ("", text.as_str()),
            };
            file.partial = rest.to_string();
            for line in complete.lines() {
                if let Some(id) = apply_line(line, &mut file.id, sessions, now) {
                    finished.push(id);
                }
            }
        }
        finished
    }
}

fn read_from(path: &Path, offset: &mut u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len < *offset {
        *offset = 0;
    }
    if len == *offset {
        return None;
    }
    file.seek(SeekFrom::Start(*offset)).ok()?;
    let mut bytes = Vec::new();
    file.take(len - *offset).read_to_end(&mut bytes).ok()?;
    *offset += bytes.len() as u64;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Live `.jsonl` files of the two newest day folders, changed in the last hours.
fn recent_files(root: &Path) -> Vec<PathBuf> {
    let dirs = |dir: &Path| -> Vec<PathBuf> {
        let mut list: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        list.sort();
        list.reverse();
        list
    };
    let mut days = Vec::new();
    'outer: for year in dirs(root) {
        for month in dirs(&year) {
            for day in dirs(&month) {
                days.push(day);
                if days.len() == 2 {
                    break 'outer;
                }
            }
        }
    }
    let now = SystemTime::now();
    days.iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .filter(|p| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age.as_secs() < FRESH_SECS)
        })
        .collect()
}

/// Applies one rollout line; returns the session id when its task completed.
pub fn apply_line(line: &str, id: &mut Option<String>, sessions: &mut Sessions, now: i64) -> Option<String> {
    let value: Value = serde_json::from_str(line).ok()?;
    let payload = value.get("payload")?;
    let kind = value.get("type").and_then(Value::as_str)?;
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    if kind == "session_meta" {
        let meta_id = text(payload, "id");
        if meta_id.is_empty() {
            return None;
        }
        sessions.entry(Agent::Codex, &meta_id, &text(payload, "cwd"), now);
        *id = Some(meta_id);
        return None;
    }
    let id = id.as_deref()?;
    let session = sessions.get_mut(Agent::Codex, id)?;
    let inner = payload.get("type").and_then(Value::as_str).unwrap_or_default();
    match (kind, inner) {
        ("event_msg", "user_message") => {
            if session.title == session.project {
                session.set_title(&text(payload, "message"));
            }
            session.work(now);
        }
        ("event_msg", "task_started") => session.work(now),
        ("event_msg", "task_complete") => {
            let was = session.state;
            session.finish(now);
            return (was != super::sessions::State::Done).then(|| id.to_string());
        }
        ("event_msg", "exec_command_begin") => {
            session.doing = Some(rules::describe("shell", payload));
            session.work(now);
        }
        ("event_msg", "token_count") => {
            let usage = &payload["info"]["total_token_usage"];
            let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
            let total = n("input_tokens") + n("output_tokens");
            if total > 0 {
                session.tokens = Some(total);
            }
        }
        ("response_item", "function_call") => {
            let name = text(payload, "name");
            let args: Value = serde_json::from_str(&text(payload, "arguments")).unwrap_or(Value::Null);
            session.doing = Some(rules::describe(&name, &args));
            let (added, removed, files) = rules::diff_of(&name, &args);
            session.add_diff(added, removed, files);
            session.work(now);
        }
        ("response_item", "custom_tool_call") => {
            let name = text(payload, "name");
            let input = serde_json::json!({ "input": text(payload, "input") });
            session.doing = Some(rules::describe(&name, &input));
            let (added, removed, files) = rules::diff_of(&name, &input);
            session.add_diff(added, removed, files);
            session.work(now);
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{rules::Doing, sessions::State};

    #[test]
    fn a_rollout_builds_a_session() {
        let lines = [
            r#"{"type":"session_meta","payload":{"id":"c1","cwd":"C:\\code\\api-server"}}"#,
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"Billing endpoints\nplease"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"bash\",\"-lc\",\"cargo test\"]}"}}"#,
            r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","input":"*** Begin Patch\n*** Update File: a.rs\n-x\n+y\n+z\n*** End Patch"}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"output_tokens":20}}}}"#,
            "not json",
        ];
        let mut sessions = Sessions::default();
        let mut id = None;
        for line in lines {
            assert_eq!(apply_line(line, &mut id, &mut sessions, 10), None);
        }
        let s = sessions.get(Agent::Codex, "c1").unwrap();
        assert_eq!((s.title.as_str(), s.project.as_str()), ("Billing endpoints", "api-server"));
        assert_eq!(s.doing, Some((Doing::Edit, "a.rs".into())));
        assert_eq!((s.added, s.removed, s.tokens), (2, 1, Some(120)));
        let done = r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#;
        assert_eq!(apply_line(done, &mut id, &mut sessions, 20), Some("c1".into()));
        assert_eq!(sessions.get(Agent::Codex, "c1").unwrap().state, State::Done);
        assert_eq!(apply_line(done, &mut id, &mut sessions, 21), None);
    }

    #[test]
    fn scans_read_only_what_was_appended() {
        let root = std::env::temp_dir().join(format!("zuno-codex-{}", std::process::id()));
        let day = root.join("2026").join("12").join("12");
        std::fs::create_dir_all(&day).unwrap();
        let path = day.join("rollout-x.jsonl");
        std::fs::write(&path, "{\"type\":\"session_meta\",\"payload\":{\"id\":\"c2\",\"cwd\":\"/w/site\"}}\n{\"type\":\"event_msg\"").unwrap();
        let mut reader = Reader::default();
        let mut sessions = Sessions::default();
        assert!(reader.scan(&root, &mut sessions, 1).is_empty());
        assert!(sessions.get(Agent::Codex, "c2").is_some());
        // The cut line is completed by the next write.
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b",\"payload\":{\"type\":\"task_complete\"}}\n").unwrap();
        drop(file);
        assert_eq!(reader.scan(&root, &mut sessions, 2), vec!["c2".to_string()]);
        assert!(reader.scan(&root, &mut sessions, 3).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
