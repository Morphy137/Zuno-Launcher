//! OpenCode sessions from its database (`opencode.db`), read-only. It is opened for a moment, and
//! only when it changed since the last read, so OpenCode's own writes are never held up.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rusqlite::{Connection, OpenFlags, OptionalExtension as _, params};
use serde_json::Value;

use super::{
    Agent,
    process::Processes,
    rules::{self, Doing},
    sessions::{self, Session, Sessions, State},
};

/// Sessions untouched for this long (seconds) are left out.
const FRESH: i64 = 6 * 3600;
/// A working session silent for this long (seconds) is checked against the running programs.
const QUIET_FOR: i64 = 60;

/// `$XDG_DATA_HOME/opencode/opencode.db`, in `~/.local/share` by default.
pub fn database() -> Option<PathBuf> {
    let data = match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => super::home()?.join(".local").join("share"),
    };
    Some(data.join("opencode").join("opencode.db"))
}

/// The files a write to the database changes: itself and its journal.
pub fn files(db: &Path) -> [PathBuf; 2] {
    [db.to_path_buf(), db.with_extension("db-wal")]
}

/// The process of a running OpenCode.
pub fn process() -> Option<u32> {
    Processes::snapshot().find("opencode.exe")
}

type Stamp = [Option<(u64, SystemTime)>; 2];

#[derive(Default)]
pub struct Reader {
    /// The database and its journal as they were at the last read.
    stamp: Stamp,
    sessions: Sessions,
}

fn stamp(db: &Path) -> Stamp {
    files(db).map(|path| std::fs::metadata(path).ok().and_then(|m| Some((m.len(), m.modified().ok()?))))
}

impl Reader {
    /// Whether the database was written since the last read. Two looks at files, to be asked often:
    /// Windows tells nobody about writes to a journal that stays open.
    pub fn is_stale(&self, db: &Path) -> bool {
        stamp(db) != self.stamp
    }

    /// The sessions as the database tells them now.
    pub fn read(&mut self, db: &Path, now: i64) -> Sessions {
        let stamp = stamp(db);
        if stamp[0].is_none() {
            (self.stamp, self.sessions) = (stamp, Sessions::default());
            return Sessions::default();
        }
        if stamp != self.stamp {
            match query(db, now) {
                Ok(sessions) => (self.stamp, self.sessions) = (stamp, sessions),
                Err(e) => eprintln!("agents: OpenCode sessions not read: {e}"),
            }
        }
        let mut found = self.sessions.clone();
        let quiet = |s: &Session| s.state != State::Done && now - s.updated > QUIET_FOR;
        if found.all().iter().any(quiet) && !Processes::snapshot().runs("opencode.exe") {
            found.close(quiet);
        }
        found
    }
}

fn query(db: &Path, now: i64) -> rusqlite::Result<Sessions> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(db, flags)?;
    db.busy_timeout(Duration::from_millis(250))?;
    db.pragma_update(None, "query_only", true)?;
    let mut statement = db.prepare(
        "SELECT id, parent_id, directory, title, summary_additions, summary_deletions, time_created, time_updated \
         FROM session WHERE time_updated >= ?1 AND time_archived IS NULL ORDER BY time_updated DESC LIMIT 60",
    )?;
    let rows = statement.query_map(params![(now - FRESH) * 1000], |r| {
        let mut session = Session::new(Agent::OpenCode, &r.get::<_, String>(0)?, &r.get::<_, String>(2)?, 0);
        // Until it names a session, OpenCode calls it "New session - <date>".
        let title: String = r.get(3)?;
        if !title.starts_with("New session") {
            session.set_title(&title);
        }
        session.added = r.get::<_, Option<u32>>(4)?.unwrap_or(0);
        session.removed = r.get::<_, Option<u32>>(5)?.unwrap_or(0);
        session.started = r.get::<_, i64>(6)? / 1000;
        session.updated = r.get::<_, i64>(7)? / 1000;
        session.turn = session.started;
        Ok((session, r.get::<_, Option<String>>(1)?))
    })?;
    let mut found = Sessions::default();
    let mut helpers = Vec::new();
    for row in rows {
        let (mut session, parent) = row?;
        follow(&db, &mut session)?;
        match parent {
            Some(parent) => helpers.push((session, parent)),
            None => found.push(session),
        }
    }
    for (helper, parent) in helpers {
        let Some(session) = found.get_mut(Agent::OpenCode, &parent) else { continue };
        session.tokens = Some(session.tokens.unwrap_or(0) + helper.tokens.unwrap_or(0));
        if session.state != State::Done && helper.state != State::Done {
            session.helpers += 1;
        }
    }
    Ok(found)
}

/// The state, model and tokens of a session, from its messages.
fn follow(db: &Connection, session: &mut Session) -> rusqlite::Result<()> {
    let parse = |text: String| serde_json::from_str::<Value>(&text).unwrap_or_default();
    let tokens: Option<i64> = db.query_row(
        "SELECT SUM(COALESCE(json_extract(data, '$.tokens.input'), 0) + COALESCE(json_extract(data, '$.tokens.output'), 0) \
         + COALESCE(json_extract(data, '$.tokens.reasoning'), 0) + COALESCE(json_extract(data, '$.tokens.cache.write'), 0)) \
         FROM message WHERE session_id = ?1",
        params![session.id],
        |r| r.get(0),
    )?;
    session.tokens = tokens.filter(|n| *n > 0).map(|n| n as u64);
    let asked: Option<i64> = db.query_row(
        "SELECT MAX(time_created) FROM message WHERE session_id = ?1 AND json_extract(data, '$.role') = 'user'",
        params![session.id],
        |r| r.get(0),
    )?;
    session.turn = asked.map_or(session.turn, |at| at / 1000);
    let last: Option<(String, Value)> = db
        .query_row(
            "SELECT id, data FROM message WHERE session_id = ?1 ORDER BY time_created DESC, id DESC LIMIT 1",
            params![session.id],
            |r| Ok((r.get(0)?, parse(r.get(1)?))),
        )
        .optional()?;
    let Some((message, last)) = last else {
        session.rest(session.updated);
        return Ok(());
    };
    session.model = last["modelID"].as_str().unwrap_or_default().to_string();
    let ended = last["time"]["completed"].as_i64().map(|at| at / 1000);
    if !last["error"].is_null() {
        session.interrupt(ended.unwrap_or(session.updated));
    } else if let Some(at) = ended.filter(|_| last["finish"] != "tool-calls") {
        session.finish(at);
    } else {
        let mut parts = db.prepare(
            "SELECT data FROM part WHERE message_id = ?1 AND json_extract(data, '$.type') = 'tool' ORDER BY id DESC LIMIT 1",
        )?;
        let tool = parts.query_row(params![message], |r| Ok(parse(r.get(0)?))).optional()?;
        session.doing = tool.map(|part| {
            let (doing, text) = describe(part["tool"].as_str().unwrap_or_default(), &part["state"]["input"]);
            (doing, sessions::relative(&text, &session.cwd))
        });
    }
    Ok(())
}

fn describe(tool: &str, input: &Value) -> (Doing, String) {
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    match tool {
        "bash" => (Doing::Command, rules::command_text(input).lines().next().unwrap_or_default().to_string()),
        "edit" | "write" | "multiedit" | "patch" => (Doing::Edit, text("filePath")),
        "read" | "list" => (Doing::Read, text("filePath")),
        "grep" | "glob" => (Doing::Search, text("pattern")),
        "webfetch" => (Doing::Web, text("url")),
        _ => (Doing::Other, tool.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fsutil::TempDir;

    #[test]
    fn sessions_follow_the_database() {
        let dir = TempDir::new("opencode-sessions");
        let path = dir.0.join("opencode.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE session (id TEXT, parent_id TEXT, directory TEXT, title TEXT, summary_additions INTEGER, \
             summary_deletions INTEGER, time_created INTEGER, time_updated INTEGER, time_archived INTEGER); \
             CREATE TABLE message (id TEXT, session_id TEXT, time_created INTEGER, data TEXT); \
             CREATE TABLE part (id TEXT, message_id TEXT, data TEXT);",
        )
        .unwrap();
        let now = 1_000_000;
        let session = |id: &str, parent: Option<&str>, title: &str, at: i64| {
            db.execute(
                "INSERT INTO session VALUES (?1, ?2, '/w/site', ?3, 4, 2, ?4, ?4, NULL)",
                params![id, parent, title, at * 1000],
            )
            .unwrap();
        };
        let message = |id: &str, session: &str, data: Value| {
            db.execute("INSERT INTO message VALUES (?1, ?2, 1, ?3)", params![id, session, data.to_string()]).unwrap();
        };
        session("works", None, "Add search", now - 5);
        session("child", Some("works"), "Look", now - 5);
        session("done", None, "New session - 2026-12-12", now - 20);
        session("failed", None, "Break", now - 30);
        session("ancient", None, "Old", now - FRESH - 1);
        let tokens = json!({ "input": 10, "output": 5, "reasoning": 1, "cache": { "read": 900, "write": 4 } });
        message("m1", "works", json!({ "role": "assistant", "modelID": "gpt-6-sol", "tokens": tokens }));
        message("m2", "child", json!({ "role": "assistant", "tokens": tokens }));
        let ended = json!({ "completed": (now - 21) * 1000 });
        message("m3", "done", json!({ "role": "assistant", "finish": "stop", "time": ended }));
        message("m4", "failed", json!({ "role": "assistant", "error": { "name": "MessageAbortedError" } }));
        let tool = json!({ "type": "tool", "tool": "edit",
            "state": { "status": "running", "input": { "filePath": "/w/site/a.ts" } } });
        db.execute("INSERT INTO part VALUES ('p', 'm1', ?1)", params![tool.to_string()]).unwrap();

        let mut reader = Reader::default();
        let found = reader.read(&path, now);
        assert_eq!(found.all().len(), 3);
        let s = found.get(Agent::OpenCode, "works").unwrap();
        assert_eq!((s.title.as_str(), s.model.as_str(), s.state), ("Add search", "gpt-6-sol", State::Working));
        assert_eq!((s.tokens, s.helpers, s.added, s.removed), (Some(40), 1, 4, 2));
        assert_eq!(s.doing, Some((Doing::Edit, "a.ts".into())));
        let s = found.get(Agent::OpenCode, "done").unwrap();
        assert_eq!((s.title.as_str(), s.finished, s.interrupted), ("site", Some(now - 21), false));
        assert!(found.get(Agent::OpenCode, "failed").unwrap().interrupted);
        assert!(reader.read(&dir.0.join("none.db"), now).all().is_empty());
    }

    /// OpenCode writes to a journal it keeps open, which only shows when the file is asked.
    #[test]
    fn a_turn_that_ends_in_the_journal_is_news_once() {
        let dir = TempDir::new("opencode-ends");
        let path = dir.0.join("opencode.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; \
             CREATE TABLE session (id TEXT, parent_id TEXT, directory TEXT, title TEXT, summary_additions INTEGER, \
             summary_deletions INTEGER, time_created INTEGER, time_updated INTEGER, time_archived INTEGER); \
             CREATE TABLE message (id TEXT, session_id TEXT, time_created INTEGER, data TEXT); \
             CREATE TABLE part (id TEXT, message_id TEXT, data TEXT);",
        )
        .unwrap();
        let now = 1_000_000;
        let write = |id: &str, at: i64, data: Value| {
            db.execute("INSERT INTO message VALUES (?1, 's', ?2, ?3)", params![id, at * 1000, data.to_string()])
                .unwrap();
        };
        let ended = |at: i64| json!({ "role": "assistant", "finish": "stop", "time": { "completed": at * 1000 } });
        let mut reader = Reader::default();
        let mut sessions = Sessions::default();
        let mut read = |now: i64| {
            assert!(reader.is_stale(&path));
            let ended = sessions.merge(&reader.read(&path, now), Agent::OpenCode, Some(now - 1));
            assert!(!reader.is_stale(&path));
            ended
        };
        // Opened: nothing was asked yet.
        db.execute("INSERT INTO session VALUES ('s', NULL, '/w', 'New session', 0, 0, ?1, ?1, NULL)", [now * 1000])
            .unwrap();
        assert!(read(now).is_empty());
        // An old turn, a new one going, its end.
        write("m1", now - 900, json!({ "role": "user" }));
        write("m2", now - 890, ended(now - 800));
        assert!(read(now + 1).is_empty());
        write("m3", now + 10, json!({ "role": "user" }));
        assert!(read(now + 10).is_empty());
        write("m4", now + 11, ended(now + 20));
        assert_eq!(read(now + 20), ["s"]);
        // The name it gives the session afterwards is no other end.
        db.execute("UPDATE session SET title = 'Fix it'", []).unwrap();
        assert!(read(now + 21).is_empty());
    }
}
