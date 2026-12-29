//! Antigravity desktop conversation metadata. No step payloads, rendered messages or account state.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OpenFlags};

pub fn root() -> Option<PathBuf> {
    std::env::home_dir().map(|home| home.join(".gemini/antigravity/conversations"))
}

#[derive(Clone, Debug, Default)]
pub struct Conversation {
    pub id: String,
    pub helpers: usize,
    pub project: String,
    pub updated: i64,
    pub working: bool,
    pub waiting: bool,
    pub completed: bool,
    pub model: String,
    pub generations: Vec<Generation>,
}

#[derive(Clone, Debug, Default)]
pub struct Generation {
    pub id: String,
    pub at: i64,
    pub model: String,
    pub input: u64,
    /// Includes reasoning.
    pub output: u64,
    pub reasoning: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

type Stamp = (u64, SystemTime);

#[derive(Debug, Clone)]
struct Snapshot {
    stamp: (Stamp, Option<Stamp>),
    usage: bool,
    active_until: i64,
    conversation: Conversation,
}

#[derive(Default, Debug, Clone)]
pub struct Reader {
    cache: HashMap<PathBuf, Snapshot>,
    index_stamp: Option<(PathBuf, Stamp, Option<Stamp>)>,
    parents: HashMap<String, String>,
    titles: HashMap<String, String>,
}

impl Reader {
    pub fn title(&self, id: &str) -> Option<&str> {
        self.titles.get(id).map(String::as_str)
    }

    /// A delegated conversation has its own database. Its parent is recorded separately,
    /// sometimes after the first response was written.
    fn refresh_index(&mut self, root: &Path) {
        let Some(dir) = root.parent() else { return };
        let path = dir.join("conversation_summaries.db");
        let stamp = |path: &Path| {
            let meta = path.metadata().ok()?;
            Some((meta.len(), meta.modified().ok()?))
        };
        let Some(db) = stamp(&path) else { return };
        let wal = stamp(&path.with_extension("db-wal")).filter(|s| s.0 > 0);
        let key = (path, db, wal);
        if self.index_stamp.as_ref() == Some(&key) {
            return;
        }
        let Ok(index) = open(&key.0, wal.is_some()) else { return };
        let Ok(mut query) = index.prepare(
            "SELECT conversation_id, parent_conversation_id FROM conversation_summaries
             WHERE parent_conversation_id <> '' AND parent_conversation_id <> conversation_id",
        ) else {
            return;
        };
        let Ok(rows) = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?))) else { return };
        let Ok(parents) = rows.collect::<rusqlite::Result<HashMap<String, String>>>() else { return };
        // Older indexes may only describe parentage.
        if let Ok(mut names) = index.prepare(
            "SELECT conversation_id, title FROM conversation_summaries WHERE title IS NOT NULL AND title <> ''",
        ) {
            let Ok(rows) = names.query_map([], |row| Ok((row.get(0)?, row.get(1)?))) else { return };
            let Ok(titles) = rows.collect::<rusqlite::Result<_>>() else { return };
            self.titles = titles;
        }
        if parents != self.parents {
            self.cache.retain(|_, s| {
                let id = &s.conversation.id;
                root_id(&self.parents, id) == root_id(&parents, id)
            });
            self.parents = parents;
        }
        self.index_stamp = Some(key);
    }

    /// Usage returns changed databases only. Live sessions stay visible until they age out.
    pub fn read(&mut self, root: &Path, since: i64, now: i64, usage: bool) -> Vec<Conversation> {
        let Ok(files) = std::fs::read_dir(root) else { return Vec::new() };
        self.refresh_index(root);
        // Keep attribution deterministic when a fork repeats a response from another database.
        let mut stamps = BTreeMap::new();
        for entry in files.flatten() {
            let path = entry.path();
            if !matches!(path.extension().and_then(|s| s.to_str()), Some("db" | "db-wal")) {
                continue;
            }
            // Windows can keep reporting the old size in directory listings while SQLite holds the WAL open.
            let meta =
                if path.extension().is_some_and(|ext| ext == "db-wal") { path.metadata() } else { entry.metadata() };
            if let Ok(meta) = meta
                && meta.is_file()
                && let Ok(time) = meta.modified()
            {
                stamps.insert(path, (meta.len(), time));
            }
        }
        self.cache.retain(|path, _| stamps.contains_key(path));
        let mut result = Vec::new();
        let mut seen = HashSet::new();
        for (path, &db) in &stamps {
            if path.extension().is_none_or(|ext| ext != "db") {
                continue;
            }
            let wal = stamps.get(&path.with_extension("db-wal")).copied().filter(|s| s.0 > 0);
            let stamp = (db, wal);
            let modified = wal.map_or(db.1, |s| s.1.max(db.1));
            if modified.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() < since.max(0) as u64 {
                self.cache.remove(path);
                continue;
            }
            let cached = self.cache.get(path);
            if cached.is_none_or(|s| s.stamp != stamp || s.usage != usage) {
                if let Ok(snapshot) = query(path, stamp, usage) {
                    self.cache.insert(path.clone(), snapshot);
                } else if usage {
                    continue;
                }
            } else if usage {
                continue;
            }
            if let Some(s) = self.cache.get_mut(path) {
                if s.conversation.updated < since {
                    s.conversation.generations.clear();
                    continue;
                }
                let generations = std::mem::take(&mut s.conversation.generations);
                let mut c = Conversation { generations, ..s.conversation.clone() };
                c.working = s.active_until > now;
                c.generations.retain(|g| g.at >= since && seen.insert(g.id.clone()));
                result.push(c);
            }
        }
        group_conversations(result, &self.parents)
    }
}

fn root_id<'a>(parents: &'a HashMap<String, String>, id: &'a str) -> &'a str {
    let mut current = id;
    // A malformed index must not make reading a conversation loop forever.
    for _ in 0..32 {
        let Some(parent) = parents.get(current) else { return current };
        current = parent;
    }
    id
}

fn group_conversations(mut logs: Vec<Conversation>, parents: &HashMap<String, String>) -> Vec<Conversation> {
    if parents.is_empty() {
        return logs;
    }
    // A root's model, project and completion take precedence over those of its helpers.
    logs.sort_by_key(|log| parents.contains_key(&log.id));
    let mut groups = BTreeMap::new();
    for mut log in logs {
        let id = root_id(parents, &log.id);
        if id == log.id {
            groups.insert(log.id.clone(), log);
            continue;
        }
        let parent = groups.entry(id.to_owned()).or_insert_with(|| Conversation {
            id: id.to_owned(),
            project: log.project.clone(),
            model: log.model.clone(),
            updated: log.updated,
            ..Default::default()
        });
        parent.generations.append(&mut log.generations);
        parent.updated = parent.updated.max(log.updated);
        if log.working {
            parent.helpers += 1;
            parent.working = true;
            parent.waiting |= log.waiting;
            parent.completed = false;
        }
    }
    groups.into_values().collect()
}

pub(crate) fn open(path: &Path, journal: bool) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    // Even a read-only SQLite connection can create -wal and -shm files on a closed database.
    let db = if journal {
        let mut shm = path.as_os_str().to_owned();
        shm.push("-shm");
        if !Path::new(&shm).exists() {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Connection::open_with_flags(path, flags)?
    } else {
        let path =
            path.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('?', "%3F").replace('#', "%23");
        Connection::open_with_flags(format!("file:{path}?immutable=1"), flags | OpenFlags::SQLITE_OPEN_URI)?
    };
    db.busy_timeout(Duration::ZERO)?;
    db.pragma_update(None, "trusted_schema", false)?;
    Ok(db)
}

fn query(path: &Path, stamp: (Stamp, Option<Stamp>), usage: bool) -> rusqlite::Result<Snapshot> {
    let db = open(path, stamp.1.is_some())?;
    let db = db.unchecked_transaction()?;
    let (kind, status, metadata): (i64, i64, Vec<u8>) = db.query_row(
        "SELECT step_type, status, metadata FROM steps WHERE metadata IS NOT NULL ORDER BY idx DESC LIMIT 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let updated = timestamp(&metadata).ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let active_until = match status {
        1 | 2 | 8 | 9 | 11 => updated.saturating_add(1800),
        // A recorded input or a finished tool can precede the next planner step.
        3 if matches!(kind, 14 | 101 | 132) => updated.saturating_add(90),
        _ => 0,
    };
    let mut c = Conversation {
        id: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        project: db
            .query_row("SELECT data FROM trajectory_metadata_blob LIMIT 1", [], |row| {
                Ok(project(row.get_ref(0)?.as_blob()?))
            })
            .unwrap_or_default(),
        updated,
        waiting: status == 9, // CORTEX_STEP_STATUS_WAITING
        completed: kind == 15 && status == 3,
        ..Default::default()
    };
    let mut steps = db.prepare("SELECT idx, metadata FROM steps WHERE step_type = 15 ORDER BY idx DESC LIMIT ?1")?;
    let mut rows = steps.query([if usage { -1 } else { 8 }])?;
    // Full generation records can include large request bodies. Resolve names from compact records
    // and reuse them for the same model enum within this conversation.
    let mut models = db.prepare("SELECT data FROM gen_metadata WHERE idx = ?1 AND length(data) <= 16384").ok();
    let mut names = HashMap::new();
    let mut codes = Vec::new();
    while let Some(row) = rows.next()? {
        let Ok(step) = row.get_ref(1)?.as_blob() else { continue };
        let Some(tokens) = bytes(step, 9) else { continue };
        let Some(at) = timestamp(step) else { continue };
        // StepMetadata.model_usage (9) counts each response once. The nested thinking
        // count (9) is a subset of output (3), and response_id (11) survives replays.
        let code = number(tokens, 1);
        let index = bytes(step, 20).map(|link| number(link, 3)).unwrap_or_default();
        if !names.contains_key(&code)
            && let Some(statement) = &mut models
            && let Ok(index) = i64::try_from(index)
            && let Ok(Some(model)) = statement.query_row([index], |r| Ok(model_name(r.get_ref(0)?.as_blob()?, code)))
        {
            names.insert(code, model);
        }
        let name = names.get(&code).cloned().unwrap_or_default();
        codes.push(code);
        if !usage && names.contains_key(&codes[0]) {
            break;
        }
        if usage {
            let id = text(tokens, 11)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{}:{}", c.id, row.get::<_, i64>(0).unwrap_or_default()));
            let output = number(tokens, 3);
            c.generations.push(Generation {
                id,
                at,
                model: name,
                input: number(tokens, 2),
                output,
                reasoning: number(tokens, 9).min(output),
                cache_read: number(tokens, 5),
                cache_write: number(tokens, 4),
            });
        }
    }
    c.model = codes.first().and_then(|code| names.get(code)).cloned().unwrap_or_default();
    for (g, code) in c.generations.iter_mut().zip(codes) {
        if g.model.is_empty() {
            g.model = names.get(&code).cloned().unwrap_or_default();
        }
    }
    Ok(Snapshot { stamp, usage, active_until, conversation: c })
}

fn project(data: &[u8]) -> String {
    let Some(uri) = bytes(data, 1).and_then(|w| text(w, 1)).and_then(|s| s.strip_prefix("file:///")) else {
        return String::new();
    };
    uri.trim_end_matches('/').rsplit('/').next().unwrap_or_default().replace("%20", " ")
}

fn timestamp(step: &[u8]) -> Option<i64> {
    [8, 7, 6, 1]
        .into_iter()
        .filter_map(|n| bytes(step, n))
        .map(|t| number(t, 1))
        .filter(|&v| v > 0)
        .max()?
        .try_into()
        .ok()
}

fn model_name(data: &[u8], code: u64) -> Option<String> {
    if bytes(data, 3).is_some() {
        return None;
    }
    let info = bytes(data, 1)?;
    let name = text(info, 19)?;
    (number(info, 3) == code
        && !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./:".contains(&b)))
    .then(|| name.into())
}

// Only length-delimited fields and varints of the local protobuf metadata are needed.
fn varint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&b, rest) = input.split_first()?;
        *input = rest;
        if shift == 63 && b > 1 {
            return None;
        }
        value |= u64::from(b & 127) << shift;
        if b < 128 {
            return Some(value);
        }
    }
    None
}

fn field(mut data: &[u8], tag: u64) -> Option<&[u8]> {
    loop {
        let key = varint(&mut data)?;
        if key == tag {
            return Some(data);
        }
        let len = match key & 7 {
            0 => {
                varint(&mut data)?;
                0
            }
            1 => 8,
            2 => usize::try_from(varint(&mut data)?).ok()?,
            5 => 4,
            _ => return None,
        };
        data = data.get(len..)?;
    }
}

fn number(data: &[u8], n: u64) -> u64 {
    field(data, n << 3).and_then(|mut b| varint(&mut b)).unwrap_or_default()
}

fn bytes(data: &[u8], n: u64) -> Option<&[u8]> {
    let mut b = field(data, n << 3 | 2)?;
    let len = usize::try_from(varint(&mut b)?).ok()?;
    b.get(..len)
}

fn text(data: &[u8], n: u64) -> Option<&str> {
    std::str::from_utf8(bytes(data, n)?).ok()
}

#[cfg(test)]
pub(crate) fn fixture(root: &Path, at: i64) {
    std::fs::create_dir_all(root).unwrap();
    let db = Connection::open(root.join("test.db")).unwrap();
    db.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE steps(idx INTEGER PRIMARY KEY, step_type INTEGER, status INTEGER, metadata BLOB);
         CREATE TABLE gen_metadata(idx INTEGER PRIMARY KEY, data BLOB);
         CREATE TABLE trajectory_metadata_blob(data BLOB);",
    )
    .unwrap();
    let mut seconds = vec![8u8];
    let mut value = at as u64;
    while value >= 128 {
        seconds.push(value as u8 | 128);
        value >>= 7;
    }
    seconds.push(value as u8);
    let mut step = vec![10, seconds.len() as u8];
    step.extend(seconds);
    step.extend(b"\x4a\x11\x08\x01\x10\x0c\x18\x08\x28\x14\x48\x03\x5a\x05reply");
    db.execute("INSERT INTO steps VALUES(1,15,3,?1)", [step]).unwrap();
    db.execute("INSERT INTO gen_metadata VALUES(0,?1)", [b"\x0a\x14\x18\x01\x9a\x01\x0fgemini-4-helium".as_slice()])
        .unwrap();
    db.execute("INSERT INTO trajectory_metadata_blob VALUES(?1)", [b"\x0a\x11\x0a\x0ffile:///C:/Zuno".as_slice()])
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_usage_once_and_refreshes_live_sessions_from_wal() {
        let root =
            std::env::temp_dir().join(format!("zuno-ag-{}-{:?}", std::process::id(), std::thread::current().id()));
        fixture(&root, 1700000000);
        let mut reader = Reader::default();
        let data = reader.read(&root, 0, 1700000000, true);
        let c = &data[0];
        assert!(c.completed && !c.working);
        assert_eq!((&*c.id, &*c.model, &*c.project), ("test", "gemini-4-helium", "Zuno"));
        let g = &c.generations[0];
        assert_eq!((&*g.id, g.at), ("reply", 1700000000));
        assert_eq!((g.input, g.output, g.reasoning, g.cache_read, g.cache_write), (12, 8, 3, 20, 0));
        assert!(reader.read(&root, 0, 1700000001, true).is_empty());
        assert!(!root.join("test.db-wal").exists());
        assert!(!root.join("test.db-shm").exists());
        let db = Connection::open(root.join("test.db")).unwrap();
        db.execute("INSERT INTO steps SELECT 2,15,2,metadata FROM steps", []).unwrap();
        let data = reader.read(&root, 0, 1700000001, true);
        assert_eq!(data[0].generations.len(), 1);
        assert!(data[0].working && !data[0].completed);
        assert!(reader.read(&root, 0, 1700000002, false)[0].working);
        let idle = reader.read(&root, 0, 1700001801, false);
        assert!(!idle[0].working && !idle[0].completed);
        assert!(reader.read(&root, 1700000001, 1700001801, false).is_empty());
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skips_truncated_or_overflowing_fields() {
        assert_eq!(bytes(&[10, 4, 1], 1), None);
        assert_eq!(timestamp(&[10, 1, 8]), None);
        assert_eq!(varint(&mut [255; 10].as_slice()), None);
        assert_eq!(number(&[0x0d, 0, 0, 0, 0, 0x10, 5], 2), 5);
    }
}
