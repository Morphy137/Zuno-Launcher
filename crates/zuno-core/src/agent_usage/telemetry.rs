//! Local per-turn exports. Only request accounting fields are accepted.
use std::{
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::Deserialize;

use super::{
    Agent, Tokens,
    parse::{self, Entry},
};

#[derive(Deserialize)]
#[serde(untagged)]
enum Time {
    Unix(i64),
    Iso(String),
}

#[derive(Deserialize)]
struct Turn {
    id: String,
    session: String,
    timestamp: Time,
    model: String,
    usage_metadata: Usage,
    cost_usd: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Usage {
    prompt_token_count: u64,
    cached_content_token_count: u64,
    candidates_token_count: u64,
    thoughts_token_count: u64,
    input_tokens: u64,
    output_tokens: u64,
    cache_read_input_tokens: u64,
    cache_creation_input_tokens: u64,
}

fn line(agent: Agent, text: &str) -> Option<Entry> {
    let turn: Turn = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if turn.id.trim().is_empty() || turn.session.trim().is_empty() {
        return None;
    }
    let at = match turn.timestamp {
        Time::Unix(t) => t,
        Time::Iso(s) => parse::timestamp(&s)?,
    };
    if !(0..=253_402_300_799).contains(&at) {
        return None;
    }
    let u = turn.usage_metadata;
    let tokens = match agent {
        Agent::ClaudeCode => Tokens {
            input: u.input_tokens,
            output: u.output_tokens,
            cache_read: u.cache_read_input_tokens,
            cache_write: u.cache_creation_input_tokens,
            ..Tokens::default()
        },
        Agent::GeminiCli | Agent::Antigravity => Tokens {
            input: u.prompt_token_count.checked_sub(u.cached_content_token_count)?,
            cache_read: u.cached_content_token_count,
            output: u.candidates_token_count.checked_add(u.thoughts_token_count)?,
            reasoning: u.thoughts_token_count,
            ..Tokens::default()
        },
        _ => return None,
    };
    if tokens.total() == 0 || tokens.total() > u32::MAX as u64 {
        return None;
    }
    Some(Entry {
        at,
        model: turn.model,
        session: turn.session,
        project: String::new(),
        tokens,
        cost: turn.cost_usd.unwrap_or_default().max(0.0),
        identity: (turn.id, String::new()),
    })
}

/// Exports can disappear, rotate or contain only partial turns. Stage new records before
/// switching providers so a failed read never mixes native and exported request IDs.
#[derive(Default)]
pub(super) struct Cursor {
    path: PathBuf,
    created: Option<SystemTime>,
    modified: Option<SystemTime>,
    len: u64,
    offset: u64,
    latest: Option<i64>,
}

impl Cursor {
    pub fn active(&self) -> bool {
        self.latest.is_some()
    }

    pub fn read(
        &mut self,
        agent: Agent,
        path: &Path,
        since: i64,
        stats: &mut super::store::ScanStats,
    ) -> std::io::Result<(bool, Vec<Entry>)> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        let created = meta.created().ok();
        let modified = meta.modified().ok();
        let len = meta.len();
        let reset = (self.latest.is_none() && len != self.len)
            || path != self.path
            || created != self.created
            || len < self.len
            || (len == self.len && modified != self.modified);
        if reset {
            *self = Self { path: path.to_owned(), created, ..Self::default() };
        }
        self.latest = self.latest.filter(|at| *at >= since);
        let mut entries = Vec::new();
        if len > self.len {
            file.seek(SeekFrom::Start(self.offset))?;
            stats.files_read += 1;
            let mut reader = BufReader::new(file);
            let mut bytes = Vec::new();
            loop {
                bytes.clear();
                let read = reader.read_until(b'\n', &mut bytes)?;
                if bytes.last() != Some(&b'\n') {
                    break;
                }
                self.offset += read as u64;
                stats.bytes_read += read as u64;
                if let Ok(text) = std::str::from_utf8(&bytes)
                    && let Some(entry) = line(agent, text)
                    && entry.at >= since
                {
                    self.latest = self.latest.max(Some(entry.at));
                    entries.push(entry);
                }
            }
        }
        self.len = len;
        self.modified = modified;
        Ok((reset, entries))
    }
}
