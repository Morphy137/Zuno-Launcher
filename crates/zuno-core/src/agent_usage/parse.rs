//! One log line at a time. Only usage and quota fields are read; message contents are
//! skipped by the deserializer and never kept.

use serde::Deserialize;

use super::Tokens;

/// A request found in a log, before names are interned.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Unix seconds.
    pub at: i64,
    pub model: String,
    pub session: String,
    /// Project folder name.
    pub project: String,
    pub tokens: Tokens,
    /// What the agent said the request cost (USD); 0 when it did not say.
    pub cost: f64,
    /// The same request logged twice has the same identity.
    pub identity: (String, String),
}

// ---- Claude Code --------------------------------------------------------------------------------

#[derive(Deserialize)]
struct ClaudeLine {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    cwd: Option<String>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    uuid: Option<String>,
    message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ClaudeUsage>,
}

#[derive(Deserialize)]
struct ClaudeUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    cache_creation: Option<CacheCreation>,
}

#[derive(Deserialize)]
struct CacheCreation {
    #[serde(default)]
    ephemeral_1h_input_tokens: u64,
}

#[derive(Deserialize)]
struct ClaudeRefusal {
    timestamp: Option<String>,
    #[serde(rename = "quotaLimits")]
    quota: Option<ClaudeQuota>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeQuota {
    status: Option<String>,
    resets_at: Option<i64>,
    rate_limit_type: Option<String>,
}

/// The window a refused request ran into: Claude Code logs which one is used up and when it resets.
pub fn claude_limit(line: &str) -> Option<super::limits::Limit> {
    if !line.contains("\"quotaLimits\"") {
        return None;
    }
    let line: ClaudeRefusal = serde_json::from_str(line).ok()?;
    let quota = line.quota.filter(|q| q.status.as_deref() == Some("rejected"))?;
    let window_minutes = match quota.rate_limit_type.as_deref()? {
        "five_hour" => 300,
        "seven_day" => 10_080,
        _ => return None,
    };
    Some(super::limits::Limit {
        agent: super::Agent::ClaudeCode,
        used_percent: 100.0,
        window_minutes,
        resets_at: quota.resets_at?,
        observed_at: timestamp(&line.timestamp?)?,
    })
}

/// A line of `~/.claude/projects/**/*.jsonl`. `None` for anything that is not a billed reply.
pub fn claude(line: &str) -> Option<Entry> {
    // Most lines are prompts, tool results and bookkeeping: skip them before parsing JSON.
    if !line.contains("\"usage\"") || !line.contains("\"assistant\"") {
        return None;
    }
    let line: ClaudeLine = serde_json::from_str(line).ok()?;
    if line.kind != "assistant" {
        return None;
    }
    let message = line.message?;
    let usage = message.usage?;
    let model = message.model.filter(|m| !m.starts_with('<'))?;
    let long = usage.cache_creation.map_or(0, |c| c.ephemeral_1h_input_tokens).min(usage.cache_creation_input_tokens);
    let tokens = Tokens {
        input: usage.input_tokens,
        output: usage.output_tokens,
        reasoning: 0,
        cache_read: usage.cache_read_input_tokens,
        cache_write: usage.cache_creation_input_tokens - long,
        cache_write_long: long,
    };
    if tokens.total() == 0 {
        return None;
    }
    let identity = match message.id {
        Some(id) => (id, line.request_id.unwrap_or_default()),
        None => (line.uuid?, String::new()),
    };
    Some(Entry {
        at: timestamp(&line.timestamp?)?,
        model,
        session: line.session_id.unwrap_or_default(),
        project: project_name(line.cwd.as_deref().unwrap_or_default()),
        tokens,
        cost: 0.0,
        identity,
    })
}

// ---- Codex ----------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct CodexLine {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    payload: Option<CodexPayload>,
}

#[derive(Deserialize)]
struct CodexPayload {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    session_id: Option<String>,
    thread_id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    info: Option<CodexInfo>,
    response_id: Option<String>,
    usage: Option<CodexUsage>,
    rate_limits: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct CodexInfo {
    total_token_usage: Option<CodexUsage>,
    last_token_usage: Option<CodexUsage>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct CodexUsage {
    /// Includes the cached and cache-written input.
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    cached_input_tokens: u64,
    #[serde(default)]
    cache_write_input_tokens: u64,
    #[serde(default)]
    reasoning_output_tokens: u64,
    /// Includes reasoning.
    #[serde(default)]
    output_tokens: u64,
}

impl CodexUsage {
    fn tokens(self) -> Tokens {
        let cache_read = self.cached_input_tokens.min(self.input_tokens);
        let cache_write = self.cache_write_input_tokens.min(self.input_tokens - cache_read);
        Tokens {
            input: self.input_tokens - cache_read - cache_write,
            output: self.output_tokens,
            reasoning: self.reasoning_output_tokens.min(self.output_tokens),
            cache_read,
            cache_write,
            cache_write_long: 0,
        }
    }
}

/// What a Codex session file said so far; kept between reads of a growing file.
#[derive(Clone, Debug, Default)]
pub struct CodexSession {
    /// The log file, which names the session when the log has no `session_meta`.
    file: String,
    session: String,
    project: String,
    model: String,
    total: CodexUsage,
    /// The log names each response with its usage, so the running totals are not counted too.
    by_response: bool,
    pub(super) limits: Vec<super::limits::Limit>,
}

impl CodexSession {
    pub fn for_file(file: &str) -> Self {
        Self { file: file.to_string(), ..Self::default() }
    }

    fn session_key(&self) -> &str {
        if self.session.is_empty() { &self.file } else { &self.session }
    }

    /// A line of `~/.codex/sessions/**/rollout-*.jsonl`. Newer logs carry one usage record per
    /// response, written before its token count; in older ones the token counts are running
    /// totals, so each event counts what it added.
    pub fn line(&mut self, line: &str) -> Option<Entry> {
        let relevant = line.contains("\"token_count\"")
            || line.contains("\"token_usage_record\"")
            || line.contains("\"rate_limits\"")
            || line.contains("\"turn_context\"")
            || line.contains("\"session_meta\"");
        if !relevant {
            return None;
        }
        let line: CodexLine = serde_json::from_str(line).ok()?;
        let payload = line.payload?;
        if line.kind == "event_msg"
            && let Some(bucket) = &payload.rate_limits
            && let Some(at) = line.timestamp.as_deref().and_then(timestamp)
        {
            super::limits::codex_bucket(&mut self.limits, bucket, at);
        }
        match line.kind.as_str() {
            "session_meta" => {
                if self.session.is_empty() {
                    self.session = payload.session_id.filter(|id| !id.is_empty()).or(payload.id).unwrap_or_default();
                    self.project = project_name(payload.cwd.as_deref().unwrap_or_default());
                }
                None
            }
            "turn_context" => {
                if let Some(model) = payload.model {
                    self.model = model;
                }
                if let Some(cwd) = payload.cwd {
                    self.project = project_name(&cwd);
                }
                None
            }
            "token_usage_record" => {
                let response = payload.response_id.filter(|id| !id.is_empty())?;
                let at = timestamp(&line.timestamp?)?;
                let tokens = payload.usage?.tokens();
                if tokens.total() == 0 {
                    return None;
                }
                if self.session.is_empty() {
                    self.session =
                        payload.session_id.filter(|id| !id.is_empty()).or(payload.thread_id).unwrap_or_default();
                }
                self.by_response = true;
                Some(Entry {
                    at,
                    model: payload.model.unwrap_or_else(|| self.model.clone()),
                    session: self.session_key().into(),
                    project: self.project.clone(),
                    tokens,
                    cost: 0.0,
                    identity: (response, String::new()),
                })
            }
            "event_msg" if payload.kind.as_deref() == Some("token_count") => {
                if self.by_response {
                    return None;
                }
                let info = payload.info?;
                let total = info.total_token_usage?;
                let previous = std::mem::replace(&mut self.total, total);
                let counted =
                    if total.input_tokens >= previous.input_tokens && total.output_tokens >= previous.output_tokens {
                        CodexUsage {
                            input_tokens: total.input_tokens - previous.input_tokens,
                            cached_input_tokens: total.cached_input_tokens.saturating_sub(previous.cached_input_tokens),
                            cache_write_input_tokens: total
                                .cache_write_input_tokens
                                .saturating_sub(previous.cache_write_input_tokens),
                            output_tokens: total.output_tokens - previous.output_tokens,
                            reasoning_output_tokens: total
                                .reasoning_output_tokens
                                .saturating_sub(previous.reasoning_output_tokens),
                        }
                    } else {
                        // The running total started over.
                        info.last_token_usage.unwrap_or(total)
                    };
                let tokens = counted.tokens();
                if tokens.total() == 0 {
                    return None;
                }
                Some(Entry {
                    at: timestamp(&line.timestamp?)?,
                    model: self.model.clone(),
                    session: self.session_key().into(),
                    project: self.project.clone(),
                    tokens,
                    cost: 0.0,
                    identity: (self.session_key().into(), format!("{}:{}", total.input_tokens, total.output_tokens)),
                })
            }
            _ => None,
        }
    }
}

// ---- Gemini CLI -----------------------------------------------------------------------------------

/// A line of a session log, or a message of the older whole-file record. Only `gemini` messages
/// carry tokens; the header line names the session.
#[derive(Deserialize)]
struct GeminiLine {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    id: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    tokens: Option<GeminiTokens>,
}

#[derive(Deserialize)]
struct GeminiRecord {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    #[serde(default)]
    messages: Vec<GeminiLine>,
}

/// The API's usage counts: `input` includes `cached`; `thoughts` and `tool` are counted apart.
#[derive(Default, Deserialize)]
#[serde(default)]
struct GeminiTokens {
    input: u64,
    output: u64,
    cached: u64,
    thoughts: u64,
    tool: u64,
}

/// What a Gemini CLI session file said so far; kept between reads of a growing file.
#[derive(Clone, Debug, Default)]
pub struct GeminiSession {
    /// The log file, which names the session until the header is read.
    file: String,
    session: String,
    project: String,
}

impl GeminiSession {
    pub fn for_file(file: &str, project: String) -> Self {
        Self { file: file.to_string(), project, ..Self::default() }
    }

    /// A line of `~/.gemini/tmp/<project>/chats/session-*.jsonl`. A reply is written again
    /// whole once its tokens arrive, so repeats share an identity.
    pub fn line(&mut self, line: &str) -> Option<Entry> {
        if !line.contains("\"tokens\"") && !line.contains("\"sessionId\"") {
            return None;
        }
        let line: GeminiLine = serde_json::from_str(line).ok()?;
        if line.kind.is_none() {
            if let Some(session) = line.session_id.filter(|_| self.session.is_empty()) {
                self.session = session;
            }
            return None;
        }
        self.message(line)
    }

    /// The older format: one JSON object with every message, rewritten on each change.
    pub fn record(&mut self, text: &str) -> Vec<Entry> {
        let Ok(record) = serde_json::from_str::<GeminiRecord>(text) else { return Vec::new() };
        if let Some(session) = record.session_id {
            self.session = session;
        }
        record.messages.into_iter().filter_map(|m| self.message(m)).collect()
    }

    fn message(&self, line: GeminiLine) -> Option<Entry> {
        if line.kind.as_deref() != Some("gemini") {
            return None;
        }
        let counts = line.tokens?;
        let prompt = counts.input.saturating_add(counts.tool);
        let cached = counts.cached.min(prompt);
        let tokens = Tokens {
            input: prompt - cached,
            output: counts.output.saturating_add(counts.thoughts),
            reasoning: counts.thoughts,
            cache_read: cached,
            ..Tokens::default()
        };
        if tokens.total() == 0 {
            return None;
        }
        let session = if self.session.is_empty() { self.file.clone() } else { self.session.clone() };
        Some(Entry {
            at: timestamp(&line.timestamp?)?,
            model: line.model.unwrap_or_else(|| "gemini".into()),
            session: session.clone(),
            project: self.project.clone(),
            tokens,
            cost: 0.0,
            identity: (session, line.id?),
        })
    }
}

// ---- Shared ---------------------------------------------------------------------------------------

/// `2026-12-11T14:03:22.123Z` (or with a numeric offset) as Unix seconds.
pub fn timestamp(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 19 || !text.is_char_boundary(19) {
        return None;
    }
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let date = crate::widgets::Date::parse(text.get(..10)?)?;
    let (h, m, s) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let zone = text[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first() {
        Some(sign @ (b'+' | b'-')) => {
            let hours: i64 = zone.get(1..3)?.parse().ok()?;
            let minutes: i64 = zone.get(4..6).and_then(|v| v.parse().ok()).unwrap_or(0);
            (hours * 3600 + minutes * 60) * if *sign == b'+' { 1 } else { -1 }
        }
        _ => 0,
    };
    Some(date.ordinal() * 86_400 + h * 3600 + m * 60 + s - offset)
}

/// The project a working directory belongs to: its folder name, with agent worktrees counted
/// under the repository they were cut from.
pub fn project_name(cwd: &str) -> String {
    let parts: Vec<&str> = cwd.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    for (i, part) in parts.iter().enumerate() {
        match *part {
            // `<repo>\.claude\worktrees\<name>`
            ".claude" if i > 0 && parts.get(i + 1) == Some(&"worktrees") => return parts[i - 1].to_string(),
            // `~\.worktrees\<repo>\<name>`
            ".worktrees" if i + 1 < parts.len() => return parts[i + 1].to_string(),
            // `~\.codex\worktrees\<id>\<repo>`
            ".codex" if parts.get(i + 1) == Some(&"worktrees") && i + 3 < parts.len() => {
                return parts[i + 3].to_string();
            }
            _ => {}
        }
    }
    parts.last().map(|p| p.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = r#"{"type":"assistant","timestamp":"2026-12-11T10:30:00.250Z","cwd":"C:\\code\\demo",
        "sessionId":"s1","requestId":"r1","message":{"id":"m1","model":"claude-opus-5-5","role":"assistant",
        "usage":{"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":300,
        "cache_creation_input_tokens":50,"cache_creation":{"ephemeral_1h_input_tokens":40,
        "ephemeral_5m_input_tokens":10}}}}"#;

    #[test]
    fn claude_replies_carry_their_tokens() {
        let entry = claude(CLAUDE).unwrap();
        assert_eq!(entry.model, "claude-opus-5-5");
        assert_eq!(entry.project, "demo");
        assert_eq!(entry.identity, ("m1".into(), "r1".into()));
        assert_eq!(
            entry.tokens,
            Tokens { input: 10, output: 20, reasoning: 0, cache_read: 300, cache_write: 10, cache_write_long: 40 }
        );
        assert_eq!(entry.at, timestamp("2026-12-11T10:30:00Z").unwrap());
    }

    #[test]
    fn codex_logs_without_a_session_meta_do_not_share_an_identity() {
        let event = r#"{"timestamp":"2026-12-11T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"output_tokens":5,"reasoning_output_tokens":4}}}}"#;
        let a = CodexSession::for_file("a.jsonl").line(event).unwrap();
        let b = CodexSession::for_file("b.jsonl").line(event).unwrap();
        assert_ne!(a.identity, b.identity);
        assert_ne!(a.session, b.session);
        assert!(a.model.is_empty());
        assert_eq!((a.tokens.reasoning, a.tokens.total()), (4, 15));
        // With a session id the copies of one session still count once.
        let meta = r#"{"type":"session_meta","payload":{"id":"s1"}}"#;
        let (mut x, mut y) = (CodexSession::for_file("a.jsonl"), CodexSession::for_file("b.jsonl"));
        x.line(meta);
        y.line(meta);
        assert_eq!(x.line(event).unwrap().identity, y.line(event).unwrap().identity);
    }

    #[test]
    fn codex_uses_response_session_without_header_and_keeps_totals_after_an_invalid_record() {
        let mut session = CodexSession::for_file("rollout.jsonl");
        let record = r#"{"type":"token_usage_record","timestamp":"2026-12-20T11:00:00Z","payload":{"session_id":"root","thread_id":"child","response_id":"r1","usage":{"input_tokens":10}}}"#;
        assert_eq!(session.line(record).unwrap().session, "root");
        let mut session = CodexSession::for_file("other.jsonl");
        assert!(session.line(&record.replace("r1", "")).is_none());
        let count = r#"{"type":"event_msg","timestamp":"2026-12-20T11:00:00Z","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10}}}}"#;
        assert_eq!(session.line(count).unwrap().tokens.total(), 10);
    }

    #[test]
    fn claude_skips_prompts_and_synthetic_replies() {
        assert!(claude(r#"{"type":"user","message":{"content":"say \"usage\" to the \"assistant\""}}"#).is_none());
        assert!(claude(&CLAUDE.replace("claude-opus-5-5", "<synthetic>")).is_none());
        assert!(claude("{ not json \"usage\" \"assistant\"").is_none());
    }

    #[test]
    fn codex_counts_what_each_event_added() {
        let mut session = CodexSession::default();
        let meta = r#"{"type":"session_meta","payload":{"id":"c1","cwd":"/home/u/.worktrees/demo/task"}}"#;
        let turn = r#"{"type":"turn_context","payload":{"model":"gpt-5.6-sol"}}"#;
        let count = |input: u64, cached: u64, output: u64| {
            format!(
                r#"{{"type":"event_msg","timestamp":"2026-12-11T11:00:00Z","payload":{{"type":"token_count",
                "info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},
                "output_tokens":{output}}}}}}}}}"#
            )
        };
        assert!(session.line(meta).is_none());
        assert!(session.line(turn).is_none());
        let first = session.line(&count(100, 40, 10)).unwrap();
        assert_eq!((first.model.as_str(), first.project.as_str()), ("gpt-5.6-sol", "demo"));
        assert_eq!(first.tokens, Tokens { input: 60, output: 10, cache_read: 40, ..Tokens::default() });
        // A repeated total (rate limit updates) adds nothing.
        assert!(session.line(&count(100, 40, 10)).is_none());
        let second = session.line(&count(250, 140, 30)).unwrap();
        assert_eq!(second.tokens, Tokens { input: 50, output: 20, cache_read: 100, ..Tokens::default() });
        let null = r#"{"type":"event_msg","payload":{"type":"token_count","info":null}}"#;
        assert!(session.line(null).is_none());
    }

    #[test]
    fn codex_usage_records_replace_the_running_totals() {
        let mut session = CodexSession::default();
        session.line(r#"{"type":"session_meta","payload":{"id":"child","session_id":"root","cwd":"/w/demo"}}"#);
        // The parent's header, copied into a forked log, names nothing.
        session.line(r#"{"type":"session_meta","payload":{"id":"root","session_id":"root","cwd":"/w/other"}}"#);
        let record = r#"{"type":"token_usage_record","timestamp":"2026-12-20T11:00:00Z","payload":{"thread_id":"child",
            "session_id":"root","response_id":"r1","model":"gpt-6.1-terra","usage":{"input_tokens":100,
            "cached_input_tokens":40,"cache_write_input_tokens":10,"output_tokens":20,"reasoning_output_tokens":5}}}"#;
        let entry = session.line(record).unwrap();
        assert_eq!((entry.model.as_str(), entry.project.as_str()), ("gpt-6.1-terra", "demo"));
        assert_eq!(entry.identity, ("r1".into(), String::new()));
        assert_eq!(
            entry.tokens,
            Tokens { input: 50, output: 20, reasoning: 5, cache_read: 40, cache_write: 10, cache_write_long: 0 }
        );
        let count = r#"{"type":"event_msg","timestamp":"2026-12-20T11:00:00Z","payload":{"type":"token_count",
            "info":{"total_token_usage":{"input_tokens":100,"output_tokens":20}}}}"#;
        assert!(session.line(count).is_none());
    }

    #[test]
    fn a_refused_claude_request_reports_its_used_up_window() {
        let refusal = |kind: &str, status: &str| {
            format!(
                r#"{{"type":"assistant","timestamp":"2026-12-02T01:55:06Z","message":{{"model":"<synthetic>"}},
                "quotaLimits":{{"status":"{status}","resetsAt":1796189400,"rateLimitType":"{kind}"}}}}"#
            )
        };
        let limit = claude_limit(&refusal("five_hour", "rejected")).unwrap();
        assert_eq!((limit.window_minutes, limit.used_percent, limit.resets_at), (300, 100.0, 1_796_189_400));
        assert_eq!(claude_limit(&refusal("seven_day", "rejected")).unwrap().window_minutes, 10_080);
        assert!(claude_limit(&refusal("five_hour", "allowed")).is_none());
        assert!(claude_limit(CLAUDE).is_none());
    }

    const GEMINI_HEADER: &str = r#"{"sessionId":"g1","projectHash":"ab12","startTime":"2026-12-11T09:00:00.000Z","lastUpdated":"2026-12-11T09:00:00.000Z","kind":"main"}"#;
    const GEMINI_REPLY: &str = r#"{"id":"m2","timestamp":"2026-12-11T09:01:00.000Z","type":"gemini","content":"done","model":"gemini-3.1-pro-preview","tokens":{"input":1200,"output":80,"cached":1000,"thoughts":20,"tool":5,"total":1305}}"#;

    #[test]
    fn gemini_replies_carry_their_tokens() {
        let mut session = GeminiSession::for_file("a.jsonl", "demo".into());
        assert!(session.line(GEMINI_HEADER).is_none());
        let user = r#"{"id":"m1","timestamp":"2026-12-11T09:00:30.000Z","type":"user","content":"say \"tokens\""}"#;
        assert!(session.line(user).is_none());
        // Written before its tokens arrived, then again with them.
        let bare = r#"{"id":"m2","timestamp":"2026-12-11T09:01:00.000Z","type":"gemini","content":"done","model":"gemini-3.1-pro-preview"}"#;
        assert!(session.line(bare).is_none());
        let entry = session.line(GEMINI_REPLY).unwrap();
        assert_eq!(
            entry.tokens,
            Tokens { input: 205, output: 100, reasoning: 20, cache_read: 1000, ..Tokens::default() }
        );
        assert_eq!(entry.identity, ("g1".into(), "m2".into()));
        assert_eq!(
            (entry.model.as_str(), entry.project.as_str(), entry.session.as_str()),
            ("gemini-3.1-pro-preview", "demo", "g1")
        );
        assert_eq!(entry.at, timestamp("2026-12-11T09:01:00Z").unwrap());
        assert!(session.line(r#"{"$set":{"lastUpdated":"2026-12-11T09:02:00.000Z"}}"#).is_none());
        assert!(session.line(r#"{"$rewindTo":"m2"}"#).is_none());
    }

    #[test]
    fn gemini_whole_file_records_list_every_reply() {
        let record = format!(
            r#"{{"sessionId":"g1","projectHash":"ab12","messages":[{GEMINI_REPLY},{{"id":"m3","type":"info","content":"x"}}]}}"#
        );
        let mut session = GeminiSession::for_file("a.json", "demo".into());
        let entries = session.record(&record);
        assert_eq!(entries.len(), 1);
        // The same reply in the newer log of the session counts once.
        let mut log = GeminiSession::for_file("a.jsonl", "demo".into());
        log.line(GEMINI_HEADER);
        assert_eq!(log.line(GEMINI_REPLY).unwrap().identity, entries[0].identity);
        assert!(session.record("{ broken").is_empty());
    }

    #[test]
    fn timestamps_and_offsets() {
        assert_eq!(timestamp("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(timestamp("1970-01-01T03:00:00.5-03:00"), Some(6 * 3600));
        assert_eq!(timestamp("yesterday"), None);
    }

    #[test]
    fn worktrees_belong_to_their_repository() {
        assert_eq!(project_name(r"C:\dev\Zuno\.claude\worktrees\task-1"), "Zuno");
        assert_eq!(project_name("/home/u/.codex/worktrees/ab12/billing"), "billing");
        assert_eq!(project_name(r"C:\dev\docs-site\"), "docs-site");
        assert_eq!(project_name(""), "");
    }
}
