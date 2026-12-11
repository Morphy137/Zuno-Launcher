//! The requests read so far. Each scan only reads what the logs appended since the last one:
//! every file keeps the offset of its last complete line. Files untouched for longer than the
//! history the reports need are never opened.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    Agent, Record,
    parse::{self, CodexSession, Entry},
};

/// The longest range (30 days) plus the period it is compared against.
pub const HISTORY_DAYS: i64 = 62;

/// Interned strings of the records.
#[derive(Default)]
pub struct Names {
    pub models: Vec<String>,
    pub projects: Vec<String>,
    sessions: u32,
    model_ids: HashMap<String, u32>,
    project_ids: HashMap<String, u32>,
    session_ids: HashMap<String, u32>,
}

fn intern(map: &mut HashMap<String, u32>, list: &mut Vec<String>, name: String) -> u32 {
    *map.entry(name).or_insert_with_key(|name| {
        list.push(name.clone());
        list.len() as u32 - 1
    })
}

struct File {
    len: u64,
    modified: SystemTime,
    /// Bytes consumed, always at a line boundary.
    offset: u64,
    codex: CodexSession,
}

/// Where the agents write their logs; `None` for a source the user turned off.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roots {
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
}

impl Roots {
    /// The default folders under the user profile (`CLAUDE_CONFIG_DIR` and `CODEX_HOME` move them).
    pub fn of_user(claude: bool, codex: bool) -> Self {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
        let folder = |var: &str, default: &str| {
            std::env::var_os(var).map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(default)))
        };
        Self {
            claude: claude.then(|| folder("CLAUDE_CONFIG_DIR", ".claude")).flatten().map(|d| d.join("projects")),
            codex: codex.then(|| folder("CODEX_HOME", ".codex")).flatten().map(|d| d.join("sessions")),
        }
    }
}

/// What the last scan did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScanStats {
    pub files_read: usize,
    pub bytes_read: u64,
    pub duration: Duration,
    /// The records differ from before the scan.
    pub changed: bool,
}

pub struct Store {
    records: Vec<Record>,
    /// Identity hash → index into `records`.
    seen: HashMap<u64, usize>,
    names: Names,
    files: HashMap<PathBuf, File>,
    /// Unix seconds → seconds on the local clock.
    local: fn(i64) -> i64,
}

impl Store {
    pub fn new(local: fn(i64) -> i64) -> Self {
        Self { records: Vec::new(), seen: HashMap::new(), names: Names::default(), files: HashMap::new(), local }
    }

    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn names(&self) -> &Names {
        &self.names
    }

    /// Reads what changed under `roots` since the last scan; `now` is Unix seconds.
    pub fn scan(&mut self, roots: &Roots, now: i64) -> ScanStats {
        let started = Instant::now();
        let mut stats = ScanStats::default();
        let cutoff = UNIX_EPOCH + Duration::from_secs((now - HISTORY_DAYS * 86_400).max(0) as u64);
        if let Some(root) = &roots.claude {
            for path in logs(root) {
                self.read(Agent::ClaudeCode, path, cutoff, now, &mut stats);
            }
        }
        if let Some(root) = &roots.codex {
            for path in logs(root) {
                self.read(Agent::Codex, path, cutoff, now, &mut stats);
            }
        }
        stats.duration = started.elapsed();
        stats
    }

    fn read(&mut self, agent: Agent, path: PathBuf, cutoff: SystemTime, now: i64, stats: &mut ScanStats) {
        let Ok(meta) = std::fs::metadata(&path) else { return };
        let (len, modified) = (meta.len(), meta.modified().unwrap_or(UNIX_EPOCH));
        if modified < cutoff {
            return;
        }
        let compressed = path.extension().is_some_and(|e| e == "zst");
        let state = self.files.get(&path);
        if state.is_some_and(|f| f.len == len && f.modified == modified) {
            return;
        }
        // A compressed file cannot be tailed, and a shorter one was rewritten: start over.
        let resume = state.filter(|f| !compressed && len >= f.offset);
        let (mut offset, mut codex) = resume.map_or_else(Default::default, |f| (f.offset, f.codex.clone()));
        let Ok(mut file) = std::fs::File::open(&path) else { return };
        if offset > 0 && file.seek(SeekFrom::Start(offset)).is_err() {
            return;
        }
        let reader: Box<dyn Read> = if compressed {
            match ruzstd::decoding::StreamingDecoder::new(file) {
                Ok(decoder) => Box::new(decoder),
                Err(_) => return,
            }
        } else {
            Box::new(file)
        };
        let mut reader = BufReader::with_capacity(128 * 1024, reader);
        let mut line = Vec::new();
        stats.files_read += 1;
        loop {
            line.clear();
            let read = match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            // The writer may be halfway through the last line: leave it for the next scan.
            if line.last() != Some(&b'\n') && !compressed {
                break;
            }
            offset += read as u64;
            stats.bytes_read += read as u64;
            let Ok(text) = std::str::from_utf8(&line) else { continue };
            let entry = match agent {
                Agent::ClaudeCode => parse::claude(text),
                Agent::Codex => codex.line(text),
            };
            if let Some(entry) = entry {
                stats.changed |= self.insert(agent, entry, now);
            }
        }
        self.files.insert(path, File { len, modified, offset, codex });
    }

    /// Adds a request, or grows the one already logged. True when something changed.
    fn insert(&mut self, agent: Agent, entry: Entry, now: i64) -> bool {
        if entry.at < now - HISTORY_DAYS * 86_400 {
            return false;
        }
        let mut hasher = DefaultHasher::new();
        (agent, &entry.identity).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(&index) = self.seen.get(&key) {
            let record = &mut self.records[index];
            let grown = record.tokens.max(entry.tokens);
            let changed = grown != record.tokens;
            record.tokens = grown;
            return changed;
        }
        let names = &mut self.names;
        let model = intern(&mut names.model_ids, &mut names.models, entry.model);
        let project = intern(&mut names.project_ids, &mut names.projects, entry.project);
        let session = *names.session_ids.entry(entry.session).or_insert_with(|| {
            names.sessions += 1;
            names.sessions - 1
        });
        self.seen.insert(key, self.records.len());
        self.records.push(Record {
            agent,
            at: entry.at,
            local: (self.local)(entry.at),
            model,
            session,
            project,
            tokens: entry.tokens,
        });
        true
    }
}

/// Every `*.jsonl` (and compressed `*.jsonl.zst`) below `root`.
fn logs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if kind.is_dir() {
                folders.push(entry.path());
            } else if name.ends_with(".jsonl") || name.ends_with(".jsonl.zst") {
                out.push(entry.path());
            }
        }
    }
    out.sort();
    out
}

/// Unix seconds now.
pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Seconds on the local clock for a Unix time, with the daylight saving rules of that date.
#[cfg(windows)]
pub fn local_seconds(at: i64) -> i64 {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime},
    };
    /// 100 ns ticks between 1601-01-01 and 1970-01-01.
    const EPOCH: i64 = 116_444_736_000_000_000;
    let ticks = (at * 10_000_000 + EPOCH).max(0) as u64;
    let utc_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local, mut back) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    let converted = unsafe {
        FileTimeToSystemTime(&utc_time, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
            && SystemTimeToFileTime(&local, &mut back).is_ok()
    };
    if !converted {
        return at;
    }
    let ticks = (i64::from(back.dwHighDateTime) << 32) | i64::from(back.dwLowDateTime);
    (ticks - EPOCH) / 10_000_000
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    const NOW: i64 = 1_796_990_400; // 2026-12-11T12:00:00Z

    fn line(id: &str, output: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-12-11T10:00:00Z","cwd":"C:\\demo","sessionId":"s","requestId":"r","message":{{"id":"{id}","model":"claude-sonnet-5-5","usage":{{"input_tokens":1,"output_tokens":{output}}}}}}}"#
        )
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zuno-usage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("project")).unwrap();
        dir
    }

    #[test]
    fn scans_read_only_what_was_appended() {
        let dir = temp("tail");
        let log = dir.join("project/a.jsonl");
        // The second line is still being written.
        let half = line("m2", 5);
        std::fs::write(&log, format!("{}\n{}", line("m1", 2), &half[..40])).unwrap();
        let roots = Roots { claude: Some(dir.clone()), codex: None };
        let mut store = Store::new(|at| at);
        let first = store.scan(&roots, NOW);
        assert_eq!((store.records().len(), first.files_read, first.changed), (1, 1, true));

        let idle = store.scan(&roots, NOW);
        assert_eq!((idle.files_read, idle.bytes_read, idle.changed), (0, 0, false));

        let mut file = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        // The rest of m2, then m1 again with more output (streamed replies repeat).
        writeln!(file, "{}\n{}", &half[40..], line("m1", 9)).unwrap();
        drop(file);
        let next = store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 2);
        assert_eq!(store.records()[0].tokens.output, 9);
        assert!(next.bytes_read < (line("m1", 2).len() + half.len() + line("m1", 9).len()) as u64);
        assert_eq!(store.names().projects, ["demo"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn copies_of_a_request_in_other_files_count_once() {
        let dir = temp("copies");
        std::fs::write(dir.join("project/a.jsonl"), format!("{}\n", line("m1", 2))).unwrap();
        std::fs::write(dir.join("project/b.jsonl"), format!("{}\n", line("m1", 2))).unwrap();
        let mut store = Store::new(|at| at);
        store.scan(&Roots { claude: Some(dir.clone()), codex: None }, NOW);
        assert_eq!(store.records().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_files_are_left_alone() {
        let dir = temp("old");
        std::fs::write(dir.join("project/a.jsonl"), format!("{}\n", line("m1", 2))).unwrap();
        let mut store = Store::new(|at| at);
        let later = unix_now() + (HISTORY_DAYS + 1) * 86_400;
        let stats = store.scan(&Roots { claude: Some(dir.clone()), codex: None }, later);
        assert_eq!((stats.files_read, store.records().len()), (0, 0));
        let _ = std::fs::remove_dir_all(dir);
    }
}
