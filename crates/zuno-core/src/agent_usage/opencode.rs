//! OpenCode keeps its history in one SQLite database (`opencode.db`, in WAL mode, often gigabytes
//! because of the message parts). Only the `message` table is read: each assistant message carries
//! its tokens, model, cost and session. The database is opened read-only for each scan and closed
//! right after, so OpenCode's writer is never held up, and a scan only fetches the rows added since
//! the last one (plus replies that were still being written).

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rusqlite::{Connection, OpenFlags, params};
use serde::Deserialize;

use super::{
    Tokens,
    parse::{Entry, project_name},
};

/// A reply without a completion time is read again on later scans for this long (ms).
const PENDING_FOR: i64 = 6 * 3600 * 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Stamp {
    db: (u64, Option<SystemTime>),
    wal: (u64, Option<SystemTime>),
}

impl Stamp {
    pub(super) fn of(db: &Path) -> Option<Self> {
        let file = |path: &Path| std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()));
        let mut wal = db.as_os_str().to_owned();
        wal.push("-wal");
        Some(Self { db: file(db)?, wal: file(&PathBuf::from(wal)).unwrap_or_default() })
    }
}

/// Where the last read stopped.
#[derive(Clone, Debug, Default)]
pub struct Cursor {
    /// The database and its WAL as last read: while both stay the same the file is not opened.
    stamp: Option<Stamp>,
    /// The highest `rowid` of `message` read so far.
    last: i64,
    /// Rows of replies still being written.
    pending: Vec<i64>,
}

#[derive(Deserialize)]
struct Message {
    role: String,
    #[serde(default)]
    cost: f64,
    #[serde(default)]
    tokens: MessageTokens,
    #[serde(rename = "modelID")]
    model: Option<String>,
    #[serde(rename = "sessionID")]
    session: Option<String>,
    time: Option<Time>,
    path: Option<WorkPath>,
}

/// `input` leaves the cache out; `reasoning` is billed as output but counted apart.
#[derive(Default, Deserialize)]
#[serde(default)]
struct MessageTokens {
    input: u64,
    output: u64,
    reasoning: u64,
    cache: Cache,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Cache {
    read: u64,
    write: u64,
}

#[derive(Deserialize)]
struct Time {
    /// Unix milliseconds.
    created: i64,
    completed: Option<i64>,
}

#[derive(Deserialize)]
struct WorkPath {
    cwd: Option<String>,
    root: Option<String>,
}

/// What one scan found.
#[derive(Debug, Default)]
pub struct Read {
    pub entries: Vec<Entry>,
    /// The database was opened (it changed since the last scan).
    pub opened: bool,
}

/// Reads the replies added to `db` since `cursor`, skipping those created before `since` (Unix
/// seconds). `now` is Unix seconds too.
pub fn read(db: &Path, cursor: &mut Cursor, since: i64, now: i64) -> Read {
    let Some(stamp) = Stamp::of(db) else {
        *cursor = Cursor::default();
        return Read::default();
    };
    if cursor.stamp == Some(stamp) && cursor.pending.is_empty() {
        return Read::default();
    }
    // A database that shrank was rewritten (a vacuum renumbers rows): read it again whole, the
    // store counts each message once.
    if cursor.stamp.is_some_and(|old| stamp.db.0 < old.db.0) {
        *cursor = Cursor::default();
    }
    match query(db, cursor, since * 1000, now * 1000) {
        Ok(entries) => {
            cursor.stamp = Some(stamp);
            Read { entries, opened: true }
        }
        Err(e) => {
            eprintln!("opencode usage not read: {e}");
            Read { entries: Vec::new(), opened: true }
        }
    }
}

/// `db` opened read-only (`mode=ro`) and without a mutex: one connection per scan, on one thread.
pub(super) fn open(db: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(db, flags)?;
    connection.busy_timeout(Duration::from_millis(250))?;
    connection.pragma_update(None, "query_only", true)?;
    // A small page cache: the rows are read once.
    connection.pragma_update(None, "cache_size", -2048)?;
    Ok(connection)
}

fn query(db: &Path, cursor: &mut Cursor, since_ms: i64, now_ms: i64) -> rusqlite::Result<Vec<Entry>> {
    let connection = open(db)?;
    let top: i64 = connection.query_row("SELECT COALESCE(MAX(rowid), 0) FROM message", [], |row| row.get(0))?;
    if top < cursor.last {
        cursor.last = 0;
        cursor.pending.clear();
    }
    let mut rows: Vec<(i64, String, String)> = Vec::new();
    let mut statement = connection.prepare(
        "SELECT rowid, id, data FROM message WHERE rowid > ?1 AND rowid <= ?2 AND time_created >= ?3 \
         AND json_extract(data, '$.role') = 'assistant' ORDER BY rowid",
    )?;
    for row in statement.query_map(params![cursor.last, top, since_ms], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        rows.push(row?);
    }
    if !cursor.pending.is_empty() {
        let mut again = connection.prepare("SELECT rowid, id, data FROM message WHERE rowid = ?1")?;
        for &rowid in &cursor.pending {
            if let Some(row) = again.query_map([rowid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.next() {
                rows.push(row?);
            }
        }
    }
    cursor.last = top;
    cursor.pending.clear();
    let mut entries = Vec::new();
    for (rowid, id, data) in rows {
        let Ok(message) = serde_json::from_str::<Message>(&data) else { continue };
        let created = message.time.as_ref().map_or(0, |t| t.created);
        if message.time.as_ref().is_some_and(|t| t.completed.is_none()) && now_ms - created < PENDING_FOR {
            cursor.pending.push(rowid);
        }
        entries.extend(entry(id, message));
    }
    Ok(entries)
}

fn entry(id: String, message: Message) -> Option<Entry> {
    if message.role != "assistant" {
        return None;
    }
    let counts = &message.tokens;
    let tokens = Tokens {
        input: counts.input,
        output: counts.output.saturating_add(counts.reasoning),
        reasoning: counts.reasoning,
        cache_read: counts.cache.read,
        cache_write: counts.cache.write,
        cache_write_long: 0,
    };
    if tokens.total() == 0 {
        return None;
    }
    let cwd = message.path.and_then(|p| p.cwd.or(p.root)).unwrap_or_default();
    Some(Entry {
        at: message.time?.created.div_euclid(1000),
        model: message.model.unwrap_or_default(),
        session: message.session.unwrap_or_default(),
        project: project_name(&cwd),
        tokens,
        cost: if message.cost.is_finite() { message.cost.max(0.0) } else { 0.0 },
        identity: (id, String::new()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_796_990_400; // 2026-12-11T12:00:00Z

    fn data(role: &str, output: u64, cost: f64, completed: bool) -> String {
        let completed = if completed { format!(",\"completed\":{}", (NOW - 50) * 1000) } else { String::new() };
        format!(
            r#"{{"role":"{role}","cost":{cost},"tokens":{{"input":100,"output":{output},"reasoning":7,"cache":{{"read":1000,"write":20}}}},"modelID":"claude-sonnet-4.5","providerID":"anthropic","sessionID":"ses_1","path":{{"cwd":"C:\\code\\demo","root":"C:\\code\\demo"}},"time":{{"created":{}{completed}}}}}"#,
            (NOW - 60) * 1000
        )
    }

    /// A database with OpenCode's `message` table, in WAL mode like OpenCode's own.
    fn database(name: &str) -> (PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("zuno-opencode-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("opencode.db");
        let writer = Connection::open(&path).unwrap();
        writer
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL,
                   time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);",
            )
            .unwrap();
        (path, writer)
    }

    fn insert(writer: &Connection, id: &str, data: &str) {
        let at = (NOW - 60) * 1000;
        writer
            .execute(
                "INSERT INTO message (id, session_id, time_created, time_updated, data) VALUES (?1, 'ses_1', ?2, ?2, ?3)",
                params![id, at, data],
            )
            .unwrap();
    }

    #[test]
    fn replies_are_read_once_and_only_when_the_database_changed() {
        let (path, writer) = database("tail");
        insert(&writer, "msg_1", &data("assistant", 50, 0.25, true));
        insert(&writer, "msg_2", &data("user", 0, 0.0, false));
        let mut cursor = Cursor::default();
        let first = read(&path, &mut cursor, NOW - 86_400, NOW);
        let [entry] = first.entries.as_slice() else { panic!("one reply: {:?}", first.entries) };
        assert_eq!(
            entry.tokens,
            Tokens { input: 100, output: 57, reasoning: 7, cache_read: 1000, cache_write: 20, cache_write_long: 0 }
        );
        assert_eq!(
            (entry.model.as_str(), entry.project.as_str(), entry.session.as_str()),
            ("claude-sonnet-4.5", "demo", "ses_1")
        );
        assert_eq!((entry.cost, entry.at), (0.25, NOW - 60));
        assert_eq!(entry.identity, ("msg_1".into(), String::new()));

        let idle = read(&path, &mut cursor, NOW - 86_400, NOW);
        assert!(!idle.opened && idle.entries.is_empty());

        insert(&writer, "msg_3", &data("assistant", 9, 0.0, true));
        let next = read(&path, &mut cursor, NOW - 86_400, NOW);
        assert_eq!(next.entries.iter().map(|e| e.identity.0.as_str()).collect::<Vec<_>>(), ["msg_3"]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn replies_still_being_written_are_read_again() {
        let (path, writer) = database("pending");
        insert(&writer, "msg_1", &data("assistant", 5, 0.0, false));
        let mut cursor = Cursor::default();
        assert_eq!(read(&path, &mut cursor, NOW - 86_400, NOW).entries[0].tokens.output, 12);
        writer.execute("UPDATE message SET data = ?1 WHERE id = 'msg_1'", [data("assistant", 40, 0.0, true)]).unwrap();
        let done = read(&path, &mut cursor, NOW - 86_400, NOW);
        assert_eq!(done.entries[0].tokens.output, 47);
        assert!(cursor.pending.is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rows_before_the_history_are_skipped_and_a_missing_database_is_nothing() {
        let (path, writer) = database("old");
        insert(&writer, "msg_1", &data("assistant", 5, 0.0, true));
        let mut cursor = Cursor::default();
        assert!(read(&path, &mut cursor, NOW, NOW).entries.is_empty());
        assert!(read(&path.with_file_name("none.db"), &mut Cursor::default(), 0, NOW).entries.is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
