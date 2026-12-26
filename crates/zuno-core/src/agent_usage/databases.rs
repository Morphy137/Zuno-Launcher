//! The added agents that keep a database instead of logs. Each is opened read-only for the read
//! and closed right after, only when it changed. Kilo is a fork of OpenCode and shares its reader.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use rusqlite::{Connection, types::Value};

use super::{
    Agent, Tokens,
    opencode::{self, Read, Stamp},
    others::{Session, known, split},
    parse::{Entry, project_name, timestamp},
};

/// Where the last read of a database stopped.
#[derive(Default)]
pub struct Cursor {
    stamp: Option<Stamp>,
    messages: opencode::Cursor,
    /// OpenClaw: the last event read, and what each session said so far.
    last: i64,
    sessions: HashMap<String, Session>,
}

/// Reads what `db` holds from `since` (Unix seconds, like `now`) on. The same request may come
/// again: the store counts it once.
pub fn read(agent: Agent, db: &Path, cursor: &mut Cursor, since: i64, now: i64) -> Read {
    if agent == Agent::Kilo {
        return opencode::read(db, &mut cursor.messages, since, now);
    }
    let Some(stamp) = Stamp::of(db) else {
        *cursor = Cursor::default();
        return Read::default();
    };
    if cursor.stamp == Some(stamp) {
        return Read::default();
    }
    let found = opencode::open(db).and_then(|connection| match agent {
        Agent::Goose => goose(&connection),
        Agent::Hermes => hermes(&connection, since),
        Agent::ZCode => zcode(&connection, since),
        _ => openclaw(&connection, cursor),
    });
    let entries = found.unwrap_or_else(|e| {
        eprintln!("{} usage not read: {e}", agent.name());
        Vec::new()
    });
    cursor.stamp = Some(stamp);
    Read { entries, opened: true }
}

/// The rows of `table` with `wanted` columns, null where this version lacks one.
fn rows(connection: &Connection, table: &str, wanted: &[&str], rest: &str) -> rusqlite::Result<Vec<Vec<Value>>> {
    let mut statement = connection.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let known: HashSet<String> = statement.query_map([table], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let columns: Vec<String> =
        wanted.iter().map(|c| if known.contains(*c) { format!("\"{c}\"") } else { "NULL".into() }).collect();
    let mut statement = connection.prepare(&format!("SELECT {} FROM {table} {rest}", columns.join(", ")))?;
    statement.query_map([], |r| (0..wanted.len()).map(|i| r.get(i)).collect())?.collect()
}

fn count(value: &Value) -> u64 {
    match value {
        Value::Integer(n) => (*n).max(0) as u64,
        Value::Real(n) => n.max(0.0) as u64,
        _ => 0,
    }
}

fn text(value: &Value) -> Option<&str> {
    match value {
        Value::Text(text) => Some(text.trim()).filter(|t| !t.is_empty()),
        _ => None,
    }
}

fn dollars(value: &Value) -> f64 {
    match value {
        Value::Real(n) if n.is_finite() => n.max(0.0),
        Value::Integer(n) => (*n).max(0) as f64,
        _ => 0.0,
    }
}

/// Unix seconds of a date, or of a number of seconds or milliseconds.
fn instant(value: &Value) -> Option<i64> {
    let number = match value {
        Value::Text(text) => match text.trim().parse::<f64>() {
            Ok(number) => number,
            Err(_) => return timestamp(text.trim()),
        },
        Value::Integer(n) => *n as f64,
        Value::Real(n) => *n,
        _ => return None,
    };
    (number > 0.0).then_some(if number > 1e11 { number / 1000.0 } else { number } as i64)
}

/// Goose sums each session.
fn goose(connection: &Connection) -> rusqlite::Result<Vec<Entry>> {
    let columns = [
        "id",
        "model_config_json",
        "created_at",
        "accumulated_input_tokens",
        "input_tokens",
        "accumulated_output_tokens",
        "output_tokens",
        "working_dir",
    ];
    let found = rows(connection, "sessions", &columns, "")?;
    let entry = |r: &Vec<Value>| {
        let config: serde_json::Value = serde_json::from_str(text(&r[1])?).ok()?;
        let id = text(&r[0])?.to_string();
        let tokens = Tokens {
            input: Some(count(&r[3])).filter(|n| *n > 0).unwrap_or_else(|| count(&r[4])),
            output: Some(count(&r[5])).filter(|n| *n > 0).unwrap_or_else(|| count(&r[6])),
            ..Tokens::default()
        };
        (tokens.total() > 0).then_some(())?;
        Some(Entry {
            at: instant(&r[2])?,
            model: config.get("model_name")?.as_str()?.to_string(),
            session: id.clone(),
            project: known(Agent::Goose, project_name(text(&r[7]).unwrap_or_default())),
            tokens,
            cost: 0.0,
            identity: (id, String::new()),
        })
    };
    Ok(found.iter().filter_map(entry).collect())
}

/// Hermes sums each session too, with thinking inside the output.
fn hermes(connection: &Connection, since: i64) -> rusqlite::Result<Vec<Entry>> {
    let columns = [
        "id",
        "model",
        "started_at",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
        "actual_cost_usd",
        "estimated_cost_usd",
        "cwd",
    ];
    let found = rows(connection, "sessions", &columns, &format!("WHERE started_at >= {since}"))?;
    let entry = |r: &Vec<Value>| {
        let id = text(&r[0])?.to_string();
        let output = count(&r[4]);
        let tokens = Tokens {
            input: count(&r[3]),
            output,
            reasoning: count(&r[7]).min(output),
            cache_read: count(&r[5]),
            cache_write: count(&r[6]),
            cache_write_long: 0,
        };
        (tokens.total() > 0).then_some(())?;
        Some(Entry {
            at: instant(&r[2])?,
            model: text(&r[1])?.to_string(),
            session: id.clone(),
            project: known(Agent::Hermes, project_name(text(&r[10]).unwrap_or_default())),
            tokens,
            cost: Some(dollars(&r[8])).filter(|c| *c > 0.0).unwrap_or_else(|| dollars(&r[9])),
            identity: (id, String::new()),
        })
    };
    Ok(found.iter().filter_map(entry).collect())
}

/// ZCode logs each request, with the cache inside the input.
fn zcode(connection: &Connection, since: i64) -> rusqlite::Result<Vec<Entry>> {
    let folders: HashMap<String, String> = rows(connection, "session", &["id", "directory"], "")?
        .iter()
        .filter_map(|r| Some((text(&r[0])?.to_string(), text(&r[1])?.to_string())))
        .collect();
    let columns = [
        "id",
        "session_id",
        "started_at",
        "model_id",
        "input_tokens",
        "output_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ];
    let recent = format!("WHERE status = 'completed' AND started_at >= {}", since * 1000);
    let found = rows(connection, "model_usage", &columns, &recent)?;
    let entry = |r: &Vec<Value>| {
        let tokens = split(count(&r[4]), count(&r[6]), count(&r[7]), count(&r[5]));
        let session = text(&r[1])?.to_string();
        (tokens.total() > 0).then_some(())?;
        Some(Entry {
            at: instant(&r[2])?,
            model: text(&r[3])?.to_string(),
            project: known(Agent::ZCode, project_name(folders.get(&session).map_or("", String::as_str))),
            session,
            tokens,
            cost: 0.0,
            identity: (text(&r[0])?.to_string(), String::new()),
        })
    };
    Ok(found.iter().filter_map(entry).collect())
}

/// Newer OpenClaw versions keep the lines of their logs in a table.
fn openclaw(connection: &Connection, cursor: &mut Cursor) -> rusqlite::Result<Vec<Entry>> {
    let top: i64 =
        connection.query_row("SELECT COALESCE(MAX(rowid), 0) FROM transcript_events", [], |row| row.get(0))?;
    if top < cursor.last {
        cursor.last = 0;
        cursor.sessions.clear();
    }
    let mut statement = connection.prepare(
        "SELECT session_id, event_json, created_at FROM transcript_events WHERE rowid > ?1 AND rowid <= ?2 \
         ORDER BY rowid",
    )?;
    let mut found = statement.query([cursor.last, top])?;
    let mut entries = Vec::new();
    while let Some(row) = found.next()? {
        let (id, json): (String, String) = (row.get(0)?, row.get(1)?);
        let Ok(event) = serde_json::from_str(&json) else { continue };
        let session = cursor
            .sessions
            .entry(id)
            .or_insert_with_key(|id| Session::named(Agent::OpenClaw, id.clone(), String::new()));
        entries.extend(session.pi(&event, instant(&row.get::<_, Value>(2)?)));
    }
    cursor.last = top;
    Ok(entries)
}
