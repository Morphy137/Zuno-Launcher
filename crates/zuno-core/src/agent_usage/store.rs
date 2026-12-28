//! The requests read so far. Each scan only reads what the logs appended since the last one:
//! every file keeps the offset of its last complete line. Files untouched for longer than the
//! history the reports need are never opened (their size and time come with the folder listing),
//! and what ages out of that history is dropped from memory on every scan. OpenCode keeps a
//! database instead of logs: [`opencode`] reads the rows added since the last scan.

use std::{
    collections::HashMap,
    fs::Metadata,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    Agent, Record, databases, limits, opencode, others,
    parse::{self, CodexSession, Entry, GeminiSession},
};
use crate::{antigravity, widgets::AgentUsageSettings};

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
    session_ids: HashMap<(Agent, String), u32>,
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
    /// Tells a file that was replaced (same path, new file) from one that grew.
    created: Option<SystemTime>,
    /// The scan that last listed it; files nobody listed any more are forgotten.
    listed: u64,
    /// Bytes consumed, always at a line boundary.
    offset: u64,
    tail: Tail,
}

/// What a growing log said so far that its next lines need.
#[derive(Clone)]
enum Tail {
    /// The windows its refused requests ran into.
    Claude(Vec<limits::Limit>),
    Codex(CodexSession),
    Gemini(GeminiSession),
    /// An agent added from the catalog.
    Other(Box<others::Session>),
}

impl Tail {
    fn new(agent: Agent, path: &Path, root: &Path) -> Self {
        let file = path.to_string_lossy();
        match agent {
            Agent::Codex => Self::Codex(CodexSession::for_file(&file)),
            Agent::GeminiCli => Self::Gemini(GeminiSession::for_file(&file, gemini_project(path, root))),
            Agent::ClaudeCode | Agent::OpenCode => Self::Claude(Vec::new()),
            _ => Self::Other(Box::new(others::Session::for_file(agent, path))),
        }
    }

    fn line(&mut self, text: &str) -> Option<Entry> {
        match self {
            Self::Claude(used_up) => {
                if let Some(limit) = parse::claude_limit(text) {
                    limits::observe(used_up, limit);
                }
                parse::claude(text)
            }
            Self::Codex(session) => session.line(text),
            Self::Gemini(session) => session.line(text),
            Self::Other(_) => None,
        }
    }

    /// The quota samples this log carried.
    fn limits(&self) -> &[limits::Limit] {
        match self {
            Self::Claude(limits) => limits,
            Self::Codex(session) => &session.limits,
            Self::Gemini(_) | Self::Other(_) => &[],
        }
    }
}

/// Gemini CLI keeps each project's chats in `<root>/<project>/chats`, the project folder holding
/// the real path in `.project_root` (older folders are a hash of it).
fn gemini_project(path: &Path, root: &Path) -> String {
    let Some(folder) = path.strip_prefix(root).ok().and_then(|p| p.components().next()) else {
        return String::new();
    };
    let folder = root.join(folder);
    std::fs::read_to_string(folder.join(".project_root"))
        .ok()
        .map(|p| parse::project_name(p.trim()))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// Where the agents write their logs; `None` for a source the user turned off.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roots {
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
    /// OpenCode's database file.
    pub opencode: Option<PathBuf>,
    pub gemini: Option<PathBuf>,
    pub antigravity: Option<PathBuf>,
    pub conversations: Option<PathBuf>,
    pub claude_telemetry: Option<PathBuf>,
    pub gemini_telemetry: Option<PathBuf>,
    /// The places of the agents added from the catalog.
    pub others: Vec<(Agent, PathBuf)>,
}

impl Roots {
    /// The default places under the user profile, for the sources the settings read.
    /// `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_DATA_HOME` (OpenCode) and `GEMINI_CLI_HOME` (the
    /// folder that holds `.gemini`) move them.
    pub fn of_user(settings: &AgentUsageSettings) -> Self {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
        let folder = |var: &str, default: &str| {
            std::env::var_os(var)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join(default)))
        };
        let on = |on: bool, var: &str, default: &str, inside: &str| {
            on.then(|| folder(var, default)).flatten().map(|d| d.join(inside))
        };
        let export = |enabled: bool, file: &str| {
            crate::catalog::CatalogCache::default_dir().filter(|_| enabled).map(|dir| dir.join("usage").join(file))
        };
        Self {
            conversations: settings.antigravity.then(antigravity::root).flatten(),
            antigravity: export(settings.antigravity, "antigravity.jsonl"),
            claude_telemetry: export(settings.claude && settings.claude_telemetry, "claude.jsonl"),
            gemini_telemetry: export(settings.gemini && settings.gemini_telemetry, "gemini.jsonl"),
            claude: on(settings.claude, "CLAUDE_CONFIG_DIR", ".claude", "projects"),
            codex: on(settings.codex, "CODEX_HOME", ".codex", "sessions"),
            opencode: on(settings.opencode, "XDG_DATA_HOME", ".local/share", "opencode/opencode.db"),
            gemini: on(settings.gemini, "GEMINI_CLI_HOME", "", ".gemini/tmp"),
            others: Agent::catalog()
                .iter()
                .filter(|agent| agent.is_on(settings))
                .flat_map(|&agent| others::places(agent).into_iter().map(move |place| (agent, place)))
                .collect(),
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
    /// The identity hash of each record, in the same order.
    keys: Vec<u64>,
    names: Names,
    files: HashMap<PathBuf, File>,
    opencode: opencode::Cursor,
    /// The databases of the added agents.
    databases: HashMap<PathBuf, databases::Cursor>,
    scans: u64,
    exports: HashMap<Agent, super::telemetry::Cursor>,
    antigravity: antigravity::Reader,
    /// Unix seconds → seconds on the local clock.
    local: fn(i64) -> i64,
}

impl Store {
    pub fn new(local: fn(i64) -> i64) -> Self {
        Self {
            records: Vec::new(),
            seen: HashMap::new(),
            keys: Vec::new(),
            names: Names::default(),
            files: HashMap::new(),
            opencode: opencode::Cursor::default(),
            databases: HashMap::new(),
            scans: 0,
            exports: HashMap::new(),
            antigravity: Default::default(),
            local,
        }
    }

    pub fn snapshot(&self, settings: &AgentUsageSettings, now: i64) -> super::report::Snapshot {
        let mut snapshot = super::report::snapshot(self.records(), self.names(), settings, now, (self.local)(now));
        for (agent, requested) in
            [(Agent::ClaudeCode, settings.claude_telemetry), (Agent::GeminiCli, settings.gemini_telemetry)]
        {
            if requested && agent.is_on(settings) && !self.importing(agent) && !snapshot.unavailable.contains(&agent) {
                snapshot.fallback.push(agent);
            }
        }
        snapshot.antigravity_sdk = settings.antigravity && self.importing(Agent::Antigravity);
        snapshot.limits = self.limits(now, settings);
        snapshot
    }

    fn importing(&self, agent: Agent) -> bool {
        self.exports.get(&agent).is_some_and(|cursor| cursor.active())
    }

    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn names(&self) -> &Names {
        &self.names
    }

    /// Quota samples come from the same incremental scan and an optional local status line.
    pub fn limits(&self, now: i64, settings: &AgentUsageSettings) -> Vec<limits::Limit> {
        let mut out = Vec::new();
        let samples = self.files.values().flat_map(|file| file.tail.limits()).copied();
        limits::merge(&mut out, samples.filter(|limit| limit.agent.is_on(settings)), now);
        if settings.claude {
            limits::merge(&mut out, limits::claude(), now);
        }
        out
    }

    /// Reads what changed under `roots` since the last scan; `now` is Unix seconds.
    pub fn scan(&mut self, roots: &Roots, now: i64) -> ScanStats {
        let started = Instant::now();
        let mut stats = ScanStats::default();
        self.scans += 1;
        let cutoff = UNIX_EPOCH + Duration::from_secs((now - HISTORY_DAYS * 86_400).max(0) as u64);
        let since = now - HISTORY_DAYS * 86_400;
        let mut retired = Vec::new();
        let mut turns = Vec::new();
        for (agent, export) in [
            (Agent::ClaudeCode, &roots.claude_telemetry),
            (Agent::GeminiCli, &roots.gemini_telemetry),
            (Agent::Antigravity, &roots.antigravity),
        ] {
            let cursor = self.exports.entry(agent).or_default();
            let active = cursor.active();
            let read = export
                .as_ref()
                .filter(|path| path.metadata().is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|t| t >= cutoff)))
                .and_then(|path| cursor.read(agent, path, since, &mut stats).ok());
            let (reset, entries) = read.unwrap_or_else(|| {
                *cursor = Default::default();
                (false, Vec::new())
            });
            if active != cursor.active() || (active && reset) {
                retired.push(agent);
            }
            turns.push((agent, entries));
        }
        stats.changed |= self.evict(now, |agent| retired.contains(&agent));
        for (agent, entries) in turns {
            for entry in entries {
                stats.changed |= self.insert(agent, entry, now);
            }
        }
        for (agent, root) in
            [(Agent::ClaudeCode, &roots.claude), (Agent::Codex, &roots.codex), (Agent::GeminiCli, &roots.gemini)]
        {
            if self.importing(agent) {
                continue;
            }
            let Some(root) = root else { continue };
            for (path, meta) in logs(root, agent) {
                self.read(agent, root, path, &meta, cutoff, now, &mut stats);
            }
        }
        if let Some(root) = &roots.conversations
            && !self.importing(Agent::Antigravity)
        {
            for conversation in self.antigravity.read(root, since, now, true) {
                for generation in conversation.generations {
                    let tokens = super::Tokens {
                        input: generation.input,
                        output: generation.output,
                        reasoning: generation.reasoning,
                        cache_read: generation.cache_read,
                        cache_write: generation.cache_write,
                        ..Default::default()
                    };
                    if tokens.total() == 0 {
                        continue;
                    }
                    let entry = Entry {
                        at: generation.at,
                        model: generation.model,
                        session: conversation.id.clone(),
                        project: conversation.project.clone(),
                        tokens,
                        cost: 0.0,
                        identity: (generation.id, String::new()),
                    };
                    stats.changed |= self.insert(Agent::Antigravity, entry, now);
                }
            }
        } else {
            self.antigravity = Default::default();
        }
        match &roots.opencode {
            Some(db) => {
                let read = opencode::read(db, &mut self.opencode, now - HISTORY_DAYS * 86_400, now);
                stats.files_read += usize::from(read.opened);
                for entry in read.entries {
                    stats.changed |= self.insert(Agent::OpenCode, entry, now);
                }
            }
            // Turned off: read it all again if it comes back.
            None => self.opencode = opencode::Cursor::default(),
        }
        // One turned off is read again from the start if it comes back.
        let mut kept = HashMap::new();
        for (agent, place) in &roots.others {
            let mut found = Vec::new();
            if others::is_database(*agent) {
                found.push(place.clone());
            } else {
                for (path, meta) in logs(place, *agent) {
                    if path.extension().is_some_and(|e| e == "sqlite") {
                        found.push(path);
                    } else {
                        self.read(*agent, place, path, &meta, cutoff, now, &mut stats);
                    }
                }
            }
            for db in found {
                let mut cursor = self.databases.remove(&db).unwrap_or_default();
                let read = databases::read(*agent, &db, &mut cursor, now - HISTORY_DAYS * 86_400, now);
                stats.files_read += usize::from(read.opened);
                for entry in read.entries {
                    stats.changed |= self.insert(*agent, entry, now);
                }
                kept.insert(db, cursor);
            }
        }
        self.databases = kept;
        let scan = self.scans;
        self.files.retain(|_, f| f.listed == scan);
        stats.duration = started.elapsed();
        stats
    }

    #[allow(clippy::too_many_arguments)]
    fn read(
        &mut self,
        agent: Agent,
        root: &Path,
        path: PathBuf,
        meta: &Metadata,
        cutoff: SystemTime,
        now: i64,
        stats: &mut ScanStats,
    ) {
        let (len, modified) = (meta.len(), meta.modified().unwrap_or(UNIX_EPOCH));
        if modified < cutoff {
            return;
        }
        let created = meta.created().ok();
        let compressed = path.extension().is_some_and(|e| e == "zst" || e == "zstd");
        // One JSON document, rewritten whole (Gemini CLI's older chats, and some added agents).
        let whole = path.extension().is_some_and(|e| e == "json");
        let scan = self.scans;
        if let Some(f) = self.files.get_mut(&path) {
            f.listed = scan;
        }
        let state = self.files.get(&path);
        if state.is_some_and(|f| f.len == len && f.modified == modified) {
            return;
        }
        // A compressed file cannot be tailed; a shorter or replaced one was rewritten: start over.
        let resume = state.filter(|f| !compressed && !whole && len >= f.offset && f.created == created);
        let (mut offset, mut tail) =
            resume.map_or_else(|| (0, Tail::new(agent, &path, root)), |f| (f.offset, f.tail.clone()));
        let Ok(mut file) = std::fs::File::open(&path) else { return };
        if whole {
            let mut text = String::new();
            if file.read_to_string(&mut text).is_err() {
                return;
            }
            stats.files_read += 1;
            stats.bytes_read += text.len() as u64;
            if let Tail::Gemini(session) = &mut tail {
                for entry in session.record(&text) {
                    stats.changed |= self.insert(agent, entry, now);
                }
            } else if let Tail::Other(session) = &mut tail {
                session.modified = modified.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                for entry in session.record(&text) {
                    stats.changed |= self.insert(agent, entry, now);
                }
            }
            self.files.insert(path, File { len, modified, created, listed: scan, offset: len, tail });
            return;
        }
        if offset > 0 && file.seek(SeekFrom::Start(offset)).is_err() {
            return;
        }
        let reader: Box<dyn Read> = if compressed {
            Box::new(Frames { source: Some(BufReader::new(file)), frame: None })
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
            if let Tail::Other(session) = &mut tail {
                for entry in session.line(text) {
                    stats.changed |= self.insert(agent, entry, now);
                }
            } else if let Some(entry) = tail.line(text) {
                stats.changed |= self.insert(agent, entry, now);
            }
        }
        stats.changed |= self.files.get(&path).map_or(&[][..], |file| file.tail.limits()) != tail.limits();
        self.files.insert(path, File { len, modified, created, listed: scan, offset, tail });
    }

    /// Drops what aged out of the history, so a long session does not keep growing. True when
    /// anything went.
    fn evict(&mut self, now: i64, switched: impl Fn(Agent) -> bool) -> bool {
        let limit = now - HISTORY_DAYS * 86_400;
        let keep = |r: &Record| r.at >= limit && !switched(r.agent);
        if self.records.iter().all(keep) {
            return false;
        }
        let (records, keys) = (std::mem::take(&mut self.records), std::mem::take(&mut self.keys));
        let old = std::mem::take(&mut self.names);
        let mut sessions: HashMap<u32, u32> = HashMap::new();
        self.seen.clear();
        for (mut record, key) in records.into_iter().zip(keys).filter(|(r, _)| keep(r)) {
            let names = &mut self.names;
            record.model = intern(&mut names.model_ids, &mut names.models, old.models[record.model as usize].clone());
            record.project =
                intern(&mut names.project_ids, &mut names.projects, old.projects[record.project as usize].clone());
            let next = sessions.len() as u32;
            record.session = *sessions.entry(record.session).or_insert(next);
            self.seen.insert(key, self.records.len());
            self.keys.push(key);
            self.records.push(record);
        }
        self.names.sessions = sessions.len() as u32;
        self.names.session_ids =
            old.session_ids.into_iter().filter_map(|(name, id)| sessions.get(&id).map(|&new| (name, new))).collect();
        true
    }

    /// Adds a request, or grows the one already logged. True when something changed.
    fn insert(&mut self, agent: Agent, entry: Entry, now: i64) -> bool {
        if entry.at < now - HISTORY_DAYS * 86_400 {
            return false;
        }
        let mut hasher = DefaultHasher::new();
        (agent, &entry.identity).hash(&mut hasher);
        let key = hasher.finish();
        let names = &mut self.names;
        let session = *names.session_ids.entry((agent, entry.session)).or_insert_with(|| {
            names.sessions += 1;
            names.sessions - 1
        });
        if let Some(&index) = self.seen.get(&key) {
            let record = &mut self.records[index];
            let grown = record.tokens.max(entry.tokens);
            let reported = record.reported.max(entry.cost);
            let regrouped = agent == Agent::Antigravity && record.session != session;
            if regrouped {
                record.session = session;
            }
            let changed = regrouped || grown != record.tokens || reported != record.reported;
            record.tokens = grown;
            record.reported = reported;
            return changed;
        }
        let model = intern(&mut names.model_ids, &mut names.models, entry.model);
        let project = intern(&mut names.project_ids, &mut names.projects, entry.project);
        self.seen.insert(key, self.records.len());
        self.keys.push(key);
        self.records.push(Record {
            agent,
            at: entry.at,
            local: (self.local)(entry.at),
            model,
            session,
            project,
            tokens: entry.tokens,
            reported: entry.cost,
        });
        true
    }
}

/// A compressed log, which may be several frames one after another (one per write).
struct Frames {
    source: Option<BufReader<std::fs::File>>,
    frame: Option<ruzstd::decoding::StreamingDecoder<BufReader<std::fs::File>, ruzstd::decoding::FrameDecoder>>,
}

impl Read for Frames {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if let Some(frame) = &mut self.frame {
                let read = frame.read(buffer)?;
                if read > 0 || buffer.is_empty() {
                    return Ok(read);
                }
                self.source = self.frame.take().map(|frame| frame.into_inner());
            }
            let Some(mut source) = self.source.take() else { return Ok(0) };
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.frame = Some(ruzstd::decoding::StreamingDecoder::new(source).map_err(std::io::Error::other)?);
        }
    }
}

/// A log changed this recently may still be open. Windows only updates a folder listing when the
/// writer closes the file, so its real size takes a `stat`.
const OPEN_FOR: Duration = Duration::from_secs(3 * 86_400);

/// Every `*.jsonl` (and compressed `*.jsonl.zst`) below `root`, with the metadata the folder
/// listing already carries (an extra `stat` only for recent files). Gemini CLI's are the
/// `*.jsonl` and older `*.json` of its `chats` folders.
fn logs(root: &Path, agent: Agent) -> Vec<(PathBuf, Metadata)> {
    let mut out = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if kind.is_dir() {
                folders.push(entry.path());
            } else if (match agent {
                Agent::GeminiCli => is_gemini_chat(&entry.path()),
                _ if Agent::catalog().contains(&agent) => others::is_log(agent, &name, &folder),
                _ => name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"),
            }) && let Ok(meta) = entry.metadata()
            {
                let path = entry.path();
                let recent = meta.modified().is_ok_and(|at| at.elapsed().is_ok_and(|age| age < OPEN_FOR));
                let meta = recent.then(|| path.metadata().ok()).flatten().unwrap_or(meta);
                out.push((path, meta));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn is_gemini_chat(path: &Path) -> bool {
    let json = path.extension().is_some_and(|e| e == "jsonl" || e == "json");
    json && path.ancestors().skip(1).any(|a| a.file_name().is_some_and(|n| n == "chats"))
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
    fn codex_limits_without_tokens_survive_idle_scans_and_expire() {
        let dir = temp("limits");
        let log = dir.join("project/a.jsonl");
        let fixture = |hour: u8, percent: u8, bucket: &str| {
            serde_json::json!({
                "type":"event_msg", "timestamp":format!("2026-12-11T{hour}:00:00Z"),
                "payload":{"type":"token_count", "info":null, "rate_limits":{"limit_id":bucket,
                    "primary":{"used_percent":percent,"window_minutes":300,"resets_at":NOW + 500}}}
            })
            .to_string()
                + "\n"
        };
        std::fs::write(&log, fixture(10, 7, "codex")).unwrap();
        let roots = Roots { codex: Some(dir.clone()), ..Roots::default() };
        let mut store = Store::new(|at| at);
        let mut settings = AgentUsageSettings { claude: false, codex: true, ..Default::default() };
        assert!(store.scan(&roots, NOW).changed);
        assert_eq!(store.limits(NOW, &settings)[0].used_percent, 7.);
        let mut file = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        file.write_all(fixture(11, 12, "codex").as_bytes()).unwrap();
        file.write_all(fixture(12, 42, "spark").as_bytes()).unwrap();
        drop(file);
        std::fs::write(dir.join("project/b.jsonl"), fixture(10, 2, "codex")).unwrap();
        store.scan(&roots, NOW);
        assert_eq!(store.scan(&roots, NOW).files_read, 0);
        assert!(store.records().is_empty());
        let samples = store.limits(NOW, &settings);
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].used_percent, 12.);
        assert_eq!(samples[0].observed_at, NOW - 3600);
        assert!(store.limits(NOW + 500, &settings).is_empty());
        settings.codex = false;
        assert!(store.limits(NOW, &settings).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scans_read_only_what_was_appended() {
        let dir = temp("tail");
        let log = dir.join("project/a.jsonl");
        // The second line is still being written.
        let half = line("m2", 5);
        std::fs::write(&log, format!("{}\n{}", line("m1", 2), &half[..40])).unwrap();
        let roots = Roots { claude: Some(dir.clone()), ..Roots::default() };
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
        store.scan(&Roots { claude: Some(dir.clone()), ..Roots::default() }, NOW);
        assert_eq!(store.records().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_ages_out_of_the_window_is_evicted_with_its_names() {
        let dir = temp("evict");
        std::fs::write(dir.join("project/a.jsonl"), format!("{}\n", line("m1", 2))).unwrap();
        let roots = Roots { claude: Some(dir.clone()), ..Roots::default() };
        let mut store = Store::new(|at| at);
        store.scan(&roots, NOW);
        assert_eq!((store.records().len(), store.keys.len(), store.seen.len()), (1, 1, 1));
        let later = store.scan(&roots, NOW + (HISTORY_DAYS + 1) * 86_400);
        assert!(later.changed);
        assert_eq!((store.records().len(), store.keys.len(), store.seen.len()), (0, 0, 0));
        assert!(store.names().models.is_empty() && store.names().projects.is_empty());
        assert!(store.names.session_ids.is_empty() && store.names.sessions == 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn indices_stay_valid_after_an_eviction() {
        let dir = temp("compact");
        let old = line("m0", 1).replace("2026-12-11T10:00:00Z", "2026-10-01T10:00:00Z").replace("\"s\"", "\"old\"");
        let log = dir.join("project/a.jsonl");
        std::fs::write(&log, format!("{}\n{}\n", old, line("m1", 2).replace("demo", "kept"))).unwrap();
        let roots = Roots { claude: Some(dir.clone()), ..Roots::default() };
        let mut store = Store::new(|at| at);
        store.scan(&roots, NOW - 40 * 86_400);
        // At that clock both lines are in the future, so both are kept.
        assert_eq!(store.records().len(), 2);
        store.scan(&roots, NOW);
        let [record] = store.records() else { panic!("one record left: {:?}", store.records()) };
        assert_eq!(store.names().projects[record.project as usize], "kept");
        assert_eq!(record.session, 0);
        assert_eq!(store.names().sessions, 1);
        assert_eq!(store.seen.values().copied().collect::<Vec<_>>(), [0]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_replaced_file_is_read_again_from_the_start() {
        let dir = temp("replaced");
        let log = dir.join("project/a.jsonl");
        std::fs::write(&log, format!("{}\n", line("m1", 2))).unwrap();
        let roots = Roots { claude: Some(dir.clone()), ..Roots::default() };
        let mut store = Store::new(|at| at);
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        // Another file takes the path (a creation time of its own) and is longer than the offset.
        store.files.get_mut(&log).unwrap().created = Some(UNIX_EPOCH);
        std::fs::write(&log, format!("{}\n{}\n{}\n", line("n1", 7), line("n2", 8), line("m1", 2))).unwrap();
        store.scan(&roots, NOW);
        let outputs: Vec<u64> = store.records().iter().map(|r| r.tokens.output).collect();
        assert_eq!(outputs, [2, 7, 8], "the lines before the old offset were read");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn files_that_left_the_listing_or_the_window_are_forgotten() {
        let dir = temp("forget");
        let log = dir.join("project/a.jsonl");
        std::fs::write(&log, format!("{}\n", line("m1", 2))).unwrap();
        let roots = Roots { claude: Some(dir.clone()), ..Roots::default() };
        let mut store = Store::new(|at| at);
        store.scan(&roots, NOW);
        assert_eq!(store.files.len(), 1);
        std::fs::remove_file(&log).unwrap();
        store.scan(&roots, NOW);
        assert!(store.files.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn gemini_chats_count_once_across_their_old_and_new_files() {
        let dir = temp("gemini");
        let chats = dir.join("zuno/chats");
        std::fs::create_dir_all(&chats).unwrap();
        std::fs::write(dir.join("zuno/.project_root"), "c:\\dev\\zuno\n").unwrap();
        let header = r#"{"sessionId":"g1","projectHash":"ab","startTime":"2026-12-11T09:00:00.000Z"}"#;
        let reply = |id: &str, output: u64| {
            format!(
                r#"{{"id":"{id}","timestamp":"2026-12-11T09:01:00.000Z","type":"gemini","content":"","model":"gemini-3.1-pro-preview","tokens":{{"input":10,"output":{output},"cached":0,"thoughts":0,"tool":0,"total":0}}}}"#
            )
        };
        let log = chats.join("session-2026-12-11T09-00-g1.jsonl");
        std::fs::write(&log, format!("{header}\n{}\n", reply("m1", 5))).unwrap();
        // The older whole-file record of the same session, migrated next to it.
        std::fs::write(
            chats.join("session-2026-12-11T09-00-g1.json"),
            format!(r#"{{"sessionId":"g1","messages":[{}]}}"#, reply("m1", 5)),
        )
        .unwrap();
        // Logs outside `chats` are not chats.
        std::fs::write(dir.join("zuno/logs.json"), format!("[{}]", reply("x", 1))).unwrap();
        let roots = Roots { gemini: Some(dir.clone()), ..Roots::default() };
        let mut store = Store::new(|at| at);
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.names().projects, ["zuno"]);
        assert_eq!(store.records()[0].agent, Agent::GeminiCli);

        let mut file = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        writeln!(file, "{}", reply("m2", 9)).unwrap();
        drop(file);
        store.scan(&roots, NOW);
        assert_eq!(store.records().iter().map(|r| r.tokens.output).collect::<Vec<_>>(), [5, 9]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn opencode_rows_join_the_records_with_their_reported_cost() {
        let dir = temp("opencode");
        let db = dir.join("opencode.db");
        let writer = rusqlite::Connection::open(&db).unwrap();
        writer
            .execute_batch(
                r#"PRAGMA journal_mode = WAL;
                CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL,
                  time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
                INSERT INTO message VALUES ('msg_1', 'ses_1', 1796983200000, 1796983200000,
                  '{"role":"assistant","cost":1.5,"tokens":{"input":10,"output":5,"reasoning":0,"cache":{"read":0,"write":0}},"modelID":"gpt-5.6-sol","sessionID":"ses_1","time":{"created":1796983200000,"completed":1796983201000}}');"#,
            )
            .unwrap();
        let roots = Roots { opencode: Some(db), ..Roots::default() };
        let mut store = Store::new(|at| at);
        assert!(store.scan(&roots, NOW).changed);
        let [record] = store.records() else { panic!("one record") };
        assert_eq!((record.agent, record.reported, record.tokens.output), (Agent::OpenCode, 1.5, 5));
        assert!(!store.scan(&roots, NOW).changed);
        drop(writer);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn local_exports_are_incremental_and_exclusive_with_native_logs() {
        let dir = temp("usage-export");
        let native = dir.join("project");
        std::fs::write(native.join("native.jsonl"), format!("{}\n", line("m1", 4))).unwrap();
        let mut roots = Roots { claude: Some(native), ..Roots::default() };
        let mut store = Store::new(|t| t);
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        let claude = dir.join("claude.jsonl");
        let turn = r#"{"id":"id","session":"s","timestamp":1796990400,"model":"claude","usage_metadata":{"input_tokens":3,"output_tokens":4,"cache_read_input_tokens":10,"cache_creation_input_tokens":2},"cost_usd":0.75}"#;
        std::fs::write(&claude, format!("{turn}\n{turn}\n")).unwrap();
        roots.claude_telemetry = Some(claude);
        let google = r#"{"id":"id","session":"s","timestamp":"2026-12-11T10:00:00Z","model":"gemini","usage_metadata":{"prompt_token_count":100,"cached_content_token_count":40,"candidates_token_count":12,"thoughts_token_count":8}}"#;
        for file in ["antigravity.jsonl", "gemini.jsonl"] {
            std::fs::write(dir.join(file), format!("{google}\n{google}\n{{}}\n")).unwrap();
        }
        roots.antigravity = Some(dir.join("antigravity.jsonl"));
        roots.gemini_telemetry = Some(dir.join("gemini.jsonl"));
        store.scan(&roots, NOW);
        let [first, second, third] = store.records() else { panic!() };
        assert_eq!((first.tokens.total(), first.reported), (19, 0.75));
        assert_eq!((second.agent, third.agent), (Agent::GeminiCli, Agent::Antigravity));
        assert_eq!((third.tokens.total(), third.tokens.reasoning, third.tokens.cache_read), (120, 8, 40));
        assert_ne!(second.session, third.session);
        let settings = AgentUsageSettings { antigravity: true, ..Default::default() };
        assert!(store.snapshot(&settings, NOW).antigravity_sdk);
        assert_eq!(store.scan(&roots, NOW).files_read, 0);
        roots.claude_telemetry = None;
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 3);
        assert_eq!(store.records().last().unwrap().tokens.total(), 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_invalid_and_partial_exports_keep_native_turns_until_a_valid_export_arrives() {
        let dir = temp("usage-fallback");
        let native = dir.join("project");
        std::fs::write(native.join("native.jsonl"), format!("{}\n", line("m1", 4))).unwrap();
        let file = dir.join("claude.jsonl");
        let roots = Roots { claude: Some(native), claude_telemetry: Some(file.clone()), ..Default::default() };
        let settings = AgentUsageSettings {
            claude: true,
            claude_telemetry: true,
            gemini: true,
            antigravity: true,
            ..Default::default()
        };
        let mut store = Store::new(|time| time);
        let turn = r#"{"id":"one","session":"s","timestamp":1796990400,"model":"claude","usage_metadata":{"output_tokens":12}}"#;
        for contents in [None, Some(""), Some("invalid\n"), Some(turn)] {
            if let Some(contents) = contents {
                std::fs::write(&file, contents).unwrap();
            }
            store.scan(&roots, NOW);
            let snapshot = store.snapshot(&settings, NOW);
            assert_eq!(snapshot.fallback, [Agent::ClaudeCode]);
            assert_eq!(snapshot.unavailable, [Agent::Codex, Agent::OpenCode, Agent::GeminiCli, Agent::Antigravity]);
            assert!(!snapshot.antigravity_sdk);
            assert_eq!(snapshot.today.totals.tokens, 5);
        }
        let mut writer = std::fs::OpenOptions::new().append(true).open(&file).unwrap();
        writeln!(writer).unwrap();
        store.scan(&roots, NOW);
        assert!(store.snapshot(&settings, NOW).fallback.is_empty());
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].tokens.total(), 12);
        let next = turn.replace("one", "two");
        writeln!(writer, "{next}").unwrap();
        assert_eq!(store.scan(&roots, NOW).bytes_read, next.len() as u64 + 1);
        assert_eq!(store.records().len(), 2);
        drop(writer);
        std::fs::write(&file, "").unwrap();
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].tokens.total(), 5);
        std::fs::write(&file, format!("{turn}\n")).unwrap();
        store.scan(&roots, NOW);
        assert_eq!(store.records()[0].tokens.total(), 12);
        std::fs::remove_file(&file).unwrap();
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].tokens.total(), 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn antigravity_groups_helpers_when_the_index_arrives_after_their_usage() {
        let dir = crate::fsutil::TempDir::new("usage-antigravity-parents");
        let root = dir.0.join("conversations");
        crate::antigravity::fixture(&root, NOW);
        std::fs::copy(root.join("test.db"), root.join("helper.db")).unwrap();
        rusqlite::Connection::open(root.join("helper.db"))
            .unwrap()
            .execute_batch(
                "UPDATE steps SET metadata = CAST(replace(metadata, 'reply', 'other') AS BLOB);
             INSERT INTO steps SELECT 2,14,3,metadata FROM steps;",
            )
            .unwrap();
        let settings = AgentUsageSettings { antigravity: true, ..Default::default() };
        let roots = Roots { conversations: Some(root.clone()), ..Default::default() };
        let mut store = Store::new(|t| t);
        store.scan(&roots, NOW);
        assert_eq!(store.snapshot(&settings, NOW).today.totals.sessions, 2);
        rusqlite::Connection::open(dir.0.join("conversation_summaries.db"))
            .unwrap()
            .execute_batch(
                "CREATE TABLE conversation_summaries(conversation_id TEXT, parent_conversation_id TEXT);
             INSERT INTO conversation_summaries VALUES ('helper','nested'), ('nested','test');",
            )
            .unwrap();
        assert!(store.scan(&roots, NOW).changed);
        let totals = store.snapshot(&settings, NOW).today.totals;
        assert_eq!((totals.sessions, totals.tokens), (1, 80));
        assert!(!store.scan(&roots, NOW).changed);
        let live = crate::antigravity::Reader::default().read(&root, NOW - 60, NOW, false);
        assert_eq!(live.len(), 1);
        assert_eq!((live[0].id.as_str(), live[0].helpers, live[0].working), ("test", 1, true));
    }

    #[test]
    fn antigravity_switches_between_conversations_and_sdk_without_counting_both() {
        let dir = temp("antigravity");
        let db = rusqlite::Connection::open(dir.join("conversation.db")).unwrap();
        // Step timestamp NOW, 6 input, 4 output (including 1 reasoning), 2 cached and 3 written.
        db.execute_batch(
            "CREATE TABLE steps (idx INTEGER, step_type INTEGER, status INTEGER, metadata BLOB);
             INSERT INTO steps VALUES (1, 15, 3, x'0a0608c0cbefd8064a0a10061804200328024801');",
        )
        .unwrap();
        drop(db);
        let sdk = dir.join("antigravity.jsonl");
        let roots = Roots { conversations: Some(dir.clone()), antigravity: Some(sdk.clone()), ..Default::default() };
        let mut store = Store::new(|time| time);
        let settings = AgentUsageSettings { antigravity: true, ..Default::default() };
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].tokens.total(), 15);
        assert_eq!(store.records()[0].tokens.reasoning, 1);
        assert!(!store.snapshot(&settings, NOW).antigravity_sdk);
        let turn = r#"{"id":"sdk","session":"s","timestamp":1796990400,"model":"gemini","usage_metadata":{"prompt_token_count":30}}"#;
        std::fs::write(&sdk, format!("{turn}\n")).unwrap();
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].tokens.total(), 30);
        assert!(store.snapshot(&settings, NOW).antigravity_sdk);
        std::fs::remove_file(&sdk).unwrap();
        store.scan(&roots, NOW);
        assert_eq!(store.records().len(), 1);
        assert_eq!(store.records()[0].tokens.total(), 15);
        assert!(!store.scan(&roots, NOW).changed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn roots_follow_the_settings() {
        let settings = AgentUsageSettings { claude: false, gemini: false, ..AgentUsageSettings::default() };
        let roots = Roots::of_user(&settings);
        assert!(roots.claude.is_none() && roots.gemini.is_none());
        assert!(roots.opencode.as_ref().is_some_and(|p| p.ends_with("opencode/opencode.db")));
    }

    #[test]
    fn old_files_are_left_alone() {
        let dir = temp("old");
        std::fs::write(dir.join("project/a.jsonl"), format!("{}\n", line("m1", 2))).unwrap();
        let mut store = Store::new(|at| at);
        let later = unix_now() + (HISTORY_DAYS + 1) * 86_400;
        let stats = store.scan(&Roots { claude: Some(dir.clone()), ..Roots::default() }, later);
        assert_eq!((stats.files_read, store.records().len()), (0, 0));
        let _ = std::fs::remove_dir_all(dir);
    }
}
