//! The agents added from the catalog: where each keeps its usage and how to read its logs. Their
//! formats belong to them and change without notice, so fields are looked up leniently and only
//! usage, model, time and folder are kept. The formats follow the ones documented by ccusage
//! (<https://github.com/ccusage/ccusage>, MIT). Databases are read by [`super::databases`].

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde_json::Value;

use super::{
    Agent, Tokens,
    parse::{Entry, project_name, timestamp},
};

/// The folders of an agent's logs, or its database files. They may not exist.
pub fn places(agent: Agent) -> Vec<PathBuf> {
    let folder = |var: &str| std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from);
    let Some(home) = folder("USERPROFILE").or_else(|| folder("HOME")) else { return Vec::new() };
    let own = |var: &str, default: &str| folder(var).unwrap_or_else(|| home.join(default));
    let data = own("XDG_DATA_HOME", ".local/share");
    let roaming = folder("APPDATA").unwrap_or_else(|| home.join("AppData/Roaming"));
    match agent {
        Agent::Copilot => vec![own("COPILOT_HOME", ".copilot").join("session-state")],
        Agent::Qwen => vec![home.join(".qwen/projects")],
        Agent::Kimi => vec![home.join(".kimi/sessions"), home.join(".kimi-code/sessions")],
        Agent::Droid => vec![home.join(".factory/sessions")],
        Agent::Amp => vec![data.join("amp/threads")],
        Agent::Pi => vec![home.join(".pi/agent/sessions")],
        Agent::OpenClaw => [".openclaw", ".clawdbot", ".moltbot"].map(|d| home.join(d).join("agents")).into(),
        Agent::Codebuff => vec![home.join(".config/manicode/projects")],
        Agent::Cline => {
            let editors = ["Code", "Code - Insiders", "Cursor", "Windsurf", "VSCodium"];
            let extension = |editor| roaming.join(editor).join("User/globalStorage/saoudrizwan.claude-dev/tasks");
            [home.join(".cline/data"), home.join(".cline/sessions")].into_iter().chain(editors.map(extension)).collect()
        }
        Agent::Grok => vec![own("GROK_HOME", ".grok").join("sessions")],
        Agent::DeepSeek => vec![own("DSH_HOME", ".dsh").join("sessions")],
        Agent::Kilo => vec![data.join("kilo/kilo.db")],
        Agent::Goose => match folder("GOOSE_PATH_ROOT") {
            Some(root) => vec![root.join("data/sessions/sessions.db")],
            None => vec![
                roaming.join("Block/goose/data/sessions/sessions.db"),
                data.join("goose/sessions/sessions.db"),
                data.join("Block/goose/sessions/sessions.db"),
            ],
        },
        Agent::Hermes => match folder("HERMES_HOME") {
            Some(root) => vec![root.join("state.db")],
            None => std::iter::once(home.join(".hermes/state.db"))
                .chain(folder("LOCALAPPDATA").map(|d| d.join("hermes/state.db")))
                .collect(),
        },
        Agent::ZCode => vec![own("ZCODE_HOME", ".zcode").join("cli/db/db.sqlite")],
        _ => Vec::new(),
    }
}

/// Whether the file `name` in `folder` holds usage of `agent`.
pub fn is_log(agent: Agent, name: &str, folder: &Path) -> bool {
    match agent {
        Agent::Copilot => name == "events.jsonl",
        Agent::Kimi => name == "wire.jsonl",
        Agent::Grok => name == "updates.jsonl",
        Agent::Codebuff => name == "chat-messages.json",
        Agent::Droid => name.ends_with(".settings.json"),
        Agent::Amp => name.ends_with(".json"),
        Agent::Cline => name == "ui_messages.json" || name.ends_with(".messages.json"),
        Agent::DeepSeek => name.starts_with("session.") && (name.ends_with(".jsonl") || name.ends_with(".jsonl.zstd")),
        Agent::OpenClaw => name.ends_with(".jsonl") || name == "openclaw-agent.sqlite",
        // Copies of calls the main sessions already have.
        Agent::Pi => name.ends_with(".jsonl") && !folder.components().any(|c| c.as_os_str() == "subagent-artifacts"),
        Agent::Qwen => name.ends_with(".jsonl"),
        _ => false,
    }
}

/// Whether `agent` keeps a database instead of logs.
pub fn is_database(agent: Agent) -> bool {
    matches!(agent, Agent::Kilo | Agent::Goose | Agent::Hermes | Agent::ZCode)
}

// ---- Lenient fields -------------------------------------------------------------------------------

fn count(value: &Value, keys: &[&str]) -> u64 {
    let number = |v: &Value| v.as_u64().or_else(|| v.as_f64().filter(|n| *n > 0.0).map(|n| n as u64));
    keys.iter().filter_map(|k| value.get(k).and_then(number)).find(|n| *n > 0).unwrap_or(0)
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str().map(str::trim).filter(|t| !t.is_empty())
}

fn money(value: Option<&Value>) -> f64 {
    value.and_then(Value::as_f64).filter(|n| n.is_finite() && *n > 0.0).unwrap_or(0.0)
}

/// Unix seconds of a date, or of a number of seconds or milliseconds.
fn instant(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::String(text) => timestamp(text),
        number => number.as_f64().filter(|n| *n > 0.0).map(|n| if n > 1e11 { n / 1000.0 } else { n } as i64),
    }
}

/// Splits a prompt that includes its cache.
pub(super) fn split(prompt: u64, read: u64, write: u64, output: u64) -> Tokens {
    let cache_read = read.min(prompt);
    let cache_write = write.min(prompt - cache_read);
    Tokens { input: prompt - cache_read - cache_write, output, cache_read, cache_write, ..Tokens::default() }
}

/// Adds the thinking an agent counts apart from the output. `total` (0 when not logged) tells how
/// much of it the other figures leave out.
fn with_thinking(mut tokens: Tokens, thinking: u64, total: u64) -> Tokens {
    let apart = if total == 0 { thinking } else { thinking.min(total.saturating_sub(tokens.total())) };
    tokens.output = tokens.output.saturating_add(apart);
    tokens.reasoning = thinking.min(tokens.output);
    tokens
}

/// Logs that do not say their folder count under the agent's name.
pub(super) fn known(agent: Agent, project: String) -> String {
    if project.is_empty() { agent.name().to_string() } else { project }
}

fn file_name(path: Option<&Path>) -> String {
    path.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `C%3A%5Cdev%5Csite` → `C:\dev\site`.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = text.get(i + 1..i + 3).filter(|_| bytes[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---- One log --------------------------------------------------------------------------------------

/// What a log said so far; kept between reads of a growing file.
#[derive(Clone, Debug)]
pub struct Session {
    agent: Agent,
    session: String,
    project: String,
    model: String,
    /// When the file last changed, for logs without a time of their own.
    pub modified: i64,
    /// Copilot's running totals of each model, with what it billed.
    totals: HashMap<String, (Tokens, f64)>,
    /// Copilot logged each request, so its running totals are not counted too.
    by_request: bool,
}

impl Session {
    pub fn named(agent: Agent, session: String, project: String) -> Self {
        Self { agent, session, project, model: String::new(), modified: 0, totals: HashMap::new(), by_request: false }
    }

    pub fn for_file(agent: Agent, path: &Path) -> Self {
        let up = |levels: usize| path.ancestors().nth(levels);
        let stem = || {
            let name = file_name(Some(path));
            name.split('.').next().unwrap_or_default().to_string()
        };
        let (session, project) = match agent {
            // `<project>/chats/[archive/]<session>.jsonl`
            Agent::Qwen => {
                let chats = path.ancestors().find(|a| a.file_name().is_some_and(|n| n == "chats"));
                (stem(), file_name(chats.and_then(Path::parent)))
            }
            // `<session>/wire.jsonl` or `<session>/agents/<agent>/wire.jsonl`
            Agent::Kimi => {
                let agents = up(2).filter(|a| a.file_name().is_some_and(|n| n == "agents"));
                (file_name(agents.map_or_else(|| up(1), Path::parent)), String::new())
            }
            Agent::Copilot | Agent::Cline | Agent::DeepSeek => (file_name(up(1)), String::new()),
            // `<url-encoded folder>/<session>/updates.jsonl`
            Agent::Grok => (file_name(up(1)), project_name(&percent_decoded(&file_name(up(2))))),
            // `<project>/chats/<chat>/chat-messages.json`
            Agent::Codebuff => (file_name(up(1)), file_name(up(3))),
            Agent::Droid => (stem(), file_name(up(1))),
            _ => (stem(), String::new()),
        };
        Self::named(agent, session, project)
    }

    /// A line of a growing log.
    pub fn line(&mut self, line: &str) -> Vec<Entry> {
        // Most lines are prompts and tool results: skip them before parsing JSON.
        let marks: &[&str] = match self.agent {
            Agent::Qwen => &["\"usageMetadata\""],
            Agent::Kimi => &["\"token_usage\"", "\"usage.record\""],
            Agent::Copilot => &["\"session.start\"", "\"session.shutdown\"", "\"session.usage_record\""],
            Agent::Grok => &["\"turn_completed\""],
            Agent::Pi => &["\"usage\"", "\"session\"", "\"model_usage\""],
            Agent::OpenClaw => &["\"usage\"", "\"session\"", "\"model_change\"", "\"model-snapshot\""],
            Agent::DeepSeek => &["\"session\"", "request", "assistant", "compaction"],
            _ => return Vec::new(),
        };
        if !marks.iter().any(|m| line.contains(m)) {
            return Vec::new();
        }
        let Ok(line) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match self.agent {
            Agent::Qwen => self.qwen(&line).into_iter().collect(),
            Agent::Kimi => self.kimi(&line).into_iter().collect(),
            Agent::Copilot => self.copilot(&line),
            Agent::Grok => self.grok(&line),
            Agent::DeepSeek => self.deepseek(&line).into_iter().collect(),
            _ => self.pi(&line, None).into_iter().collect(),
        }
    }

    /// A file that is one JSON document, rewritten whole on each change.
    pub fn record(&mut self, text: &str) -> Vec<Entry> {
        let Ok(root) = serde_json::from_str::<Value>(text) else { return Vec::new() };
        match self.agent {
            Agent::Droid => self.droid(&root).into_iter().collect(),
            Agent::Amp => self.amp(&root),
            Agent::Codebuff => self.codebuff(&root),
            Agent::Cline => self.cline(&root),
            _ => Vec::new(),
        }
    }

    fn entry(&self, at: i64, model: &str, tokens: Tokens, cost: f64, identity: (String, String)) -> Option<Entry> {
        (tokens.total() > 0).then(|| Entry {
            at,
            model: model.to_string(),
            session: self.session.clone(),
            project: known(self.agent, self.project.clone()),
            tokens,
            cost,
            identity,
        })
    }

    /// An identity for requests without an id: the same figures at the same time are the same one.
    fn figures(&self, time: Option<&Value>, tokens: &Tokens) -> (String, String) {
        let Tokens { input, output, cache_read, cache_write, .. } = tokens;
        let time = time.map(Value::to_string).unwrap_or_default();
        (self.session.clone(), format!("{time}:{input}:{output}:{cache_read}:{cache_write}"))
    }

    /// Qwen Code counts like Gemini: the prompt includes the cache and thinking may go apart.
    fn qwen(&mut self, line: &Value) -> Option<Entry> {
        if text(line, "type") != Some("assistant") {
            return None;
        }
        if let Some(cwd) = text(line, "cwd") {
            self.project = project_name(cwd);
        }
        if let Some(session) = text(line, "sessionId") {
            self.session = session.to_string();
        }
        let usage = line.get("usageMetadata")?;
        let (prompt, total) = (count(usage, &["promptTokenCount"]), count(usage, &["totalTokenCount"]));
        let output = match usage.get("candidatesTokenCount").and_then(Value::as_u64) {
            Some(output) if total > prompt => output.min(total - prompt),
            Some(output) => output,
            None => total.saturating_sub(prompt),
        };
        let tokens = with_thinking(
            split(prompt, count(usage, &["cachedContentTokenCount"]), 0, output),
            count(usage, &["thoughtsTokenCount"]),
            total,
        );
        let time = line.get("timestamp");
        self.entry(instant(time)?, text(line, "model").unwrap_or("qwen"), tokens, 0.0, self.figures(time, &tokens))
    }

    fn kimi(&self, line: &Value) -> Option<Entry> {
        const DEFAULT: &str = "kimi-for-coding";
        let read = |usage: &Value| Tokens {
            input: count(usage, &["input_other", "inputOther"]),
            output: count(usage, &["output"]),
            cache_read: count(usage, &["input_cache_read", "inputCacheRead"]),
            cache_write: count(usage, &["input_cache_creation", "inputCacheCreation"]),
            ..Tokens::default()
        };
        if text(line, "type") == Some("usage.record") {
            // The ones scoped to the session add up its turns.
            if text(line, "usageScope") != Some("turn") {
                return None;
            }
            let tokens = read(line.get("usage")?);
            let model = text(line, "model").unwrap_or(DEFAULT).trim_start_matches("kimi-code/");
            let time = line.get("time");
            return self.entry(instant(time)?, model, tokens, 0.0, self.figures(time, &tokens));
        }
        let message = line.get("message").filter(|m| text(m, "type") == Some("StatusUpdate"))?;
        let payload = message.get("payload")?;
        let tokens = read(payload.get("token_usage")?);
        let time = line.get("timestamp");
        let identity = match text(payload, "message_id") {
            Some(id) => (self.session.clone(), id.to_string()),
            None => self.figures(time, &tokens),
        };
        self.entry(instant(time)?, DEFAULT, tokens, 0.0, identity)
    }

    /// Newer Copilot logs carry one record per request; in older ones each shutdown carries the
    /// running totals of every model, so it counts what they grew.
    fn copilot(&mut self, line: &Value) -> Vec<Entry> {
        // A billed credit is one cent, counted in billionths.
        let dollars = |of: &Value| money(of.get("totalNanoAiu")) / 1e9 * 0.01;
        let read = |usage: &Value| {
            let mut tokens = split(
                count(usage, &["inputTokens"]),
                count(usage, &["cacheReadTokens"]),
                count(usage, &["cacheWriteTokens"]),
                count(usage, &["outputTokens"]),
            );
            tokens.reasoning = count(usage, &["reasoningTokens"]).min(tokens.output);
            tokens
        };
        let named = |model: &str| model.trim_end_matches("-internal").trim_end_matches("-1m").to_string();
        let Some(data) = line.get("data") else { return Vec::new() };
        if text(line, "type") == Some("session.start") {
            if let Some(cwd) = data.get("context").and_then(|c| text(c, "cwd")) {
                self.project = project_name(cwd);
            }
            return Vec::new();
        }
        let Some(at) = instant(line.get("timestamp")) else { return Vec::new() };
        let event = text(line, "id").unwrap_or_default().to_string();
        if text(line, "type") == Some("session.usage_record") {
            self.by_request = true;
            let Some(usage) = data.get("usage") else { return Vec::new() };
            let accounting = usage.get("accounting");
            let source = accounting.and_then(|a| text(a, "sourceSessionId"));
            let sequence = accounting.map_or(0, |a| count(a, &["sequence"]));
            // A record copied to another session keeps its source and number.
            let identity = match source {
                Some(source) if sequence > 0 => (source.to_string(), sequence.to_string()),
                _ => (self.session.clone(), event),
            };
            let cost = usage.get("copilotUsage").map_or(0.0, dollars);
            let model = named(text(usage, "model").unwrap_or("copilot"));
            return self.entry(at, &model, read(usage), cost, identity).into_iter().collect();
        }
        let watermarks = data.get("usageAccountingWatermarks").and_then(Value::as_object);
        self.by_request |= watermarks.is_some_and(|w| w.values().any(|n| n.as_u64().is_some_and(|n| n > 0)));
        let Some(models) = data.get("modelMetrics").and_then(Value::as_object).filter(|_| !self.by_request) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (model, metrics) in models {
            let Some(usage) = metrics.get("usage") else { continue };
            let model = named(model);
            let now = (read(usage), dollars(metrics));
            let (before, billed) = self.totals.insert(model.clone(), now).unwrap_or_default();
            let (total, cost) = now;
            let grown = if total.output >= before.output && total.prompt() >= before.prompt() {
                let tokens = Tokens {
                    input: total.input.saturating_sub(before.input),
                    output: total.output - before.output,
                    reasoning: total.reasoning.saturating_sub(before.reasoning),
                    cache_read: total.cache_read.saturating_sub(before.cache_read),
                    cache_write: total.cache_write.saturating_sub(before.cache_write),
                    cache_write_long: 0,
                };
                (tokens, (cost - billed).max(0.0))
            } else {
                // The totals started over.
                now
            };
            out.extend(self.entry(
                at,
                &model,
                grown.0,
                grown.1,
                (format!("{}:{event}:{at}", self.session), model.clone()),
            ));
        }
        out
    }

    /// Grok writes the usage of each finished turn, split by model.
    fn grok(&self, line: &Value) -> Vec<Entry> {
        let Some(params) = line.get("params") else { return Vec::new() };
        let update = params.get("update").filter(|u| text(u, "sessionUpdate") == Some("turn_completed"));
        let Some(usage) = update.and_then(|u| u.get("usage")) else { return Vec::new() };
        let meta = params.get("_meta");
        let time = meta.and_then(|m| m.get("agentTimestampMs"));
        let Some(at) = instant(time).or_else(|| instant(line.get("timestamp"))) else { return Vec::new() };
        let event = meta.and_then(|m| text(m, "eventId"));
        let read = |model: &str, usage: &Value| {
            let mut tokens = split(
                count(usage, &["inputTokens"]),
                count(usage, &["cachedReadTokens"]),
                count(usage, &["cacheCreationTokens"]),
                count(usage, &["outputTokens"]),
            );
            tokens.reasoning = count(usage, &["reasoningTokens"]).min(tokens.output);
            // Ticks of a ten-billionth of a dollar.
            let cost = money(usage.get("costUsdTicks")) / 1e10;
            let turn = event.map_or_else(|| format!("{}:{at}", self.session), str::to_string);
            self.entry(at, model, tokens, cost, (turn, model.to_string()))
        };
        match usage.get("modelUsage").and_then(Value::as_object).filter(|m| !m.is_empty()) {
            Some(models) => models.iter().filter_map(|(model, usage)| read(model, usage)).collect(),
            None => read("grok", usage).into_iter().collect(),
        }
    }

    /// Pi and OpenClaw share the format of their sessions. A forked session copies its parent's
    /// entries with their ids and times, so the copies share an identity. `fallback` is the time
    /// of an entry that does not say it.
    pub(super) fn pi(&mut self, line: &Value, fallback: Option<i64>) -> Option<Entry> {
        let kind = text(line, "type")?;
        if kind == "session" {
            if let Some(cwd) = text(line, "cwd") {
                self.project = project_name(cwd);
            }
            return None;
        }
        let source = line.get("data").filter(|d| d.is_object()).unwrap_or(line);
        if kind == "model_change" || text(line, "customType") == Some("model-snapshot") {
            if let Some(model) = text(source, "modelId").or_else(|| text(source, "model")) {
                self.model = model.to_string();
            }
            return None;
        }
        let holder = if kind == "message" { line.get("message")? } else { line };
        let usage = holder.get("usage")?;
        let tokens = Tokens {
            input: count(usage, &["input"]),
            output: count(usage, &["output"]),
            cache_read: count(usage, &["cacheRead"]),
            cache_write: count(usage, &["cacheWrite"]),
            ..Tokens::default()
        };
        // Compactions and tool results do not name the model: it is the session's.
        let model = text(holder, "model").or_else(|| text(holder, "modelId"));
        if let Some(model) = model.filter(|_| kind == "message") {
            self.model = model.to_string();
        }
        let model = model.unwrap_or(&self.model);
        let time = line.get("timestamp").or_else(|| holder.get("timestamp"));
        let at = instant(time).or(fallback)?;
        let (_, figures) = self.figures(None, &tokens);
        let id = if self.agent == Agent::Pi { text(line, "id").unwrap_or_default() } else { &self.session };
        let identity = (id.to_string(), format!("{at}{figures}"));
        self.entry(at, model, tokens, money(usage.get("cost").and_then(|c| c.get("total"))), identity)
    }

    /// Generations of a log and forks of a session repeat the requests with their times.
    fn deepseek(&mut self, line: &Value) -> Option<Entry> {
        let kind = text(line, "type")?;
        if kind == "session" {
            if let Some(id) = text(line, "id") {
                self.session = id.to_string();
            }
            self.project = project_name(text(line, "cwd").unwrap_or_default());
            return None;
        }
        let data = line.get("data")?;
        if matches!(kind, "request/header" | "request/context") {
            let place = data.get("header").unwrap_or(data);
            if let Some(model) = place.get("config").unwrap_or(place).get("model").and_then(Value::as_str) {
                self.model = model.to_string();
            }
            return None;
        }
        if !matches!(kind, "assistant/message" | "assistant/attempt" | "compaction/summary") {
            return None;
        }
        // A reply cut short only has the usage of its stream.
        let streamed = || {
            let chunks = data.get("stream")?.as_array()?;
            chunks.iter().rev().find_map(|c| c.get("usage").or_else(|| c.get("data")?.get("usage")))
        };
        let usage = data.get("usage").filter(|u| u.is_object()).or_else(streamed)?;
        let tokens = Tokens {
            input: count(usage, &["inputTokens"]),
            output: count(usage, &["outputTokens"]),
            cache_read: count(usage, &["cacheReadTokens"]),
            cache_write: count(usage, &["cacheWriteTokens"]),
            ..Tokens::default()
        };
        let time = line.get("time");
        let (_, figures) = self.figures(time, &tokens);
        let model = text(data, "model").unwrap_or(&self.model);
        self.entry(instant(time)?, model, tokens, 0.0, (String::new(), figures))
    }

    /// Droid keeps the running totals of a session next to its log.
    fn droid(&self, root: &Value) -> Option<Entry> {
        let usage = root.get("tokenUsage")?;
        let tokens = Tokens {
            input: count(usage, &["inputTokens"]),
            output: count(usage, &["outputTokens"]),
            cache_read: count(usage, &["cacheReadTokens"]),
            cache_write: count(usage, &["cacheCreationTokens"]),
            ..Tokens::default()
        };
        let tokens = with_thinking(tokens, count(usage, &["thinkingTokens"]), count(usage, &["totalTokens"]));
        let at = instant(root.get("providerLockTimestamp")).unwrap_or(self.modified);
        let model = text(root, "model").unwrap_or("droid").trim_start_matches("custom:");
        self.entry(at, model, tokens, 0.0, (self.session.clone(), String::new()))
    }

    /// Amp keeps a ledger of requests in each thread; newer threads carry the usage in the messages.
    fn amp(&mut self, root: &Value) -> Vec<Entry> {
        let project = root.pointer("/env/initial/trees/0/displayName").and_then(Value::as_str);
        self.project = project.map(project_name).unwrap_or_default();
        let messages = root.get("messages").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let cache =
            |usage: &Value| (count(usage, &["cacheReadInputTokens"]), count(usage, &["cacheCreationInputTokens"]));
        if let Some(events) = root.pointer("/usageLedger/events").and_then(Value::as_array) {
            return events
                .iter()
                .filter_map(|event| {
                    let figures = event.get("tokens")?;
                    let to = event.get("toMessageId").filter(|id| !id.is_null());
                    let reply = messages.iter().find(|m| to.is_some() && m.get("messageId") == to);
                    let (cache_read, cache_write) = reply.and_then(|m| m.get("usage")).map(cache).unwrap_or_default();
                    let tokens = Tokens {
                        input: count(figures, &["input"]),
                        output: count(figures, &["output"]),
                        cache_read,
                        cache_write,
                        ..Tokens::default()
                    };
                    let time = event.get("timestamp");
                    let identity = match text(event, "id") {
                        Some(id) => (self.session.clone(), id.to_string()),
                        None => self.figures(time, &tokens),
                    };
                    self.entry(instant(time)?, text(event, "model").unwrap_or("amp"), tokens, 0.0, identity)
                })
                .collect();
        }
        let replies = messages.iter().filter(|m| text(m, "role") == Some("assistant"));
        replies
            .filter_map(|message| {
                let usage = message.get("usage")?;
                let (cache_read, cache_write) = cache(usage);
                let tokens = Tokens {
                    input: count(usage, &["inputTokens"]),
                    output: count(usage, &["outputTokens"]),
                    cache_read,
                    cache_write,
                    ..Tokens::default()
                };
                let time = usage.get("timestamp").or_else(|| message.get("timestamp"));
                let model = text(usage, "model").or_else(|| text(message, "model")).unwrap_or("amp");
                let identity = match message.get("messageId") {
                    Some(id) => (self.session.clone(), id.to_string()),
                    None => self.figures(time, &tokens),
                };
                self.entry(instant(time)?, model, tokens, 0.0, identity)
            })
            .collect()
    }

    fn codebuff(&self, root: &Value) -> Vec<Entry> {
        let messages = root.as_array().map_or(&[][..], Vec::as_slice);
        // `2026-12-11T10-20-30.000Z`, for messages without a time.
        let chat = self
            .session
            .split_once('T')
            .and_then(|(day, time)| timestamp(&format!("{day}T{}", time.replacen('-', ":", 2))));
        let read = |message: &Value| {
            let role = text(message, "variant").or_else(|| text(message, "role"));
            if !matches!(role, Some("ai" | "agent" | "assistant")) {
                return None;
            }
            let metadata = message.get("metadata")?;
            let usage = [metadata.get("usage"), metadata.pointer("/codebuff/usage")]
                .into_iter()
                .flatten()
                .find(|u| count(u, &["outputTokens", "output_tokens", "completionTokens", "completion_tokens"]) > 0)?;
            let tokens = Tokens {
                input: count(usage, &["inputTokens", "input_tokens", "promptTokens", "prompt_tokens"]),
                output: count(usage, &["outputTokens", "output_tokens", "completionTokens", "completion_tokens"]),
                cache_read: count(usage, &["cacheReadInputTokens", "cache_read_input_tokens"]),
                cache_write: count(usage, &["cacheCreationInputTokens", "cache_creation_input_tokens"]),
                ..Tokens::default()
            };
            let time = message.get("timestamp").or_else(|| message.get("createdAt"));
            let model = text(metadata, "model").or_else(|| text(usage, "model")).unwrap_or("codebuff");
            let identity = match text(message, "id") {
                Some(id) => (self.session.clone(), id.to_string()),
                None => self.figures(time, &tokens),
            };
            self.entry(instant(time).or(chat)?, model, tokens, 0.0, identity)
        };
        messages.iter().filter_map(read).collect()
    }

    /// The editors' extension logs each request as text inside a message; the terminal version has
    /// the figures as fields, with the cache inside the input.
    fn cline(&self, root: &Value) -> Vec<Entry> {
        if let Some(messages) = root.get("messages").and_then(Value::as_array) {
            return messages
                .iter()
                .filter(|m| text(m, "role") == Some("assistant"))
                .filter_map(|message| {
                    let metrics = message.get("metrics")?;
                    let tokens = split(
                        count(metrics, &["inputTokens"]),
                        count(metrics, &["cacheReadTokens"]),
                        count(metrics, &["cacheWriteTokens"]),
                        count(metrics, &["outputTokens"]),
                    );
                    let time = message.get("ts").or_else(|| message.get("timestamp"));
                    let model = text(message.get("modelInfo")?, "id")?;
                    let cost = money(metrics.get("cost"));
                    self.entry(instant(time)?, model, tokens, cost, self.figures(time, &tokens))
                })
                .collect();
        }
        let messages = root.as_array().map_or(&[][..], Vec::as_slice);
        messages
            .iter()
            .filter(|m| text(m, "say") == Some("api_req_started") && m.get("partial") != Some(&Value::Bool(true)))
            .filter_map(|message| {
                let figures: Value = serde_json::from_str(text(message, "text")?).ok()?;
                let tokens = Tokens {
                    input: count(&figures, &["tokensIn"]),
                    output: count(&figures, &["tokensOut"]),
                    cache_read: count(&figures, &["cacheReads"]),
                    cache_write: count(&figures, &["cacheWrites"]),
                    ..Tokens::default()
                };
                let time = message.get("ts");
                let model = text(message.get("modelInfo")?, "modelId")?;
                self.entry(instant(time)?, model, tokens, money(figures.get("cost")), self.figures(time, &tokens))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_usage::store::{Roots, Store};

    const NOW: i64 = 1_796_990_400; // 2026-12-11T12:00:00Z

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("zuno-others-{name}-{}-{unique}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Model, project, input, output, cache read, cache write and cost of each request, in order.
    type Row = (String, String, [u64; 4], f64);

    fn rows(store: &Store) -> Vec<Row> {
        let names = store.names();
        let mut records: Vec<_> = store.records().to_vec();
        records.sort_by_key(|r| (r.at, r.tokens.total()));
        let row = |r: &crate::agent_usage::Record| {
            let t = r.tokens;
            (
                names.models[r.model as usize].clone(),
                names.projects[r.project as usize].clone(),
                [t.input, t.output, t.cache_read, t.cache_write],
                (r.reported * 1e6).round() / 1e6,
            )
        };
        records.iter().map(row).collect()
    }

    fn scan(agent: Agent, root: PathBuf) -> Vec<Row> {
        let mut store = Store::new(|at| at);
        let roots = Roots { others: vec![(agent, root)], ..Roots::default() };
        store.scan(&roots, NOW);
        let first = rows(&store);
        // Nothing changed: nothing is read or counted again.
        assert_eq!(store.scan(&roots, NOW).files_read, 0);
        assert_eq!(rows(&store), first);
        first
    }

    fn check(agent: Agent, files: &[(&str, &str)], expected: &[(&str, &str, [u64; 4], f64)]) {
        let folder = Folder::new(agent.id());
        for (file, text) in files {
            folder.write(file, text);
        }
        let found = scan(agent, folder.0.clone());
        let expected: Vec<Row> = expected.iter().map(|(m, p, t, c)| (m.to_string(), p.to_string(), *t, *c)).collect();
        assert_eq!(found, expected, "{agent:?}");
    }

    #[test]
    fn qwen_splits_the_cache_and_counts_thinking_apart_once() {
        let line = r#"{"type":"assistant","sessionId":"s","timestamp":"2026-12-11T10:00:00.000Z","model":"qwen3-coder","usageMetadata":{"promptTokenCount":100,"candidatesTokenCount":20,"thoughtsTokenCount":5,"cachedContentTokenCount":60,"totalTokenCount":125}}"#;
        check(
            Agent::Qwen,
            &[("site/chats/s.jsonl", &format!("{line}\n")), ("site/chats/archive/s.jsonl", &format!("{line}\n"))],
            &[("qwen3-coder", "site", [40, 25, 60, 0], 0.0)],
        );
    }

    #[test]
    fn kimi_reads_both_formats_and_skips_session_totals() {
        let old = r#"{"timestamp":1796980000.5,"message":{"type":"StatusUpdate","payload":{"message_id":"m1","token_usage":{"input_other":10,"output":5,"input_cache_read":100,"input_cache_creation":3}}}}"#;
        let new = [
            r#"{"type":"usage.record","usageScope":"turn","time":1796981000000,"model":"kimi-code/k3","usage":{"inputOther":7,"output":2,"inputCacheRead":9,"inputCacheCreation":0}}"#,
            r#"{"type":"usage.record","usageScope":"session","time":1796981000001,"model":"kimi-code/k3","usage":{"inputOther":700,"output":2}}"#,
        ];
        check(
            Agent::Kimi,
            &[("g/s1/wire.jsonl", &format!("{old}\n")), ("w/s2/agents/a/wire.jsonl", &format!("{}\n", new.join("\n")))],
            &[("kimi-for-coding", "Kimi Code", [10, 5, 100, 3], 0.0), ("k3", "Kimi Code", [7, 2, 9, 0], 0.0)],
        );
    }

    #[test]
    fn copilot_counts_what_each_shutdown_added() {
        let shutdown = |id: &str, time: &str, input: u64, output: u64, billed: u64| {
            format!(
                r#"{{"type":"session.shutdown","id":"{id}","timestamp":"{time}","data":{{"modelMetrics":{{"claude-sonnet-4.5-1m":{{"requests":{{"count":1}},"usage":{{"inputTokens":{input},"outputTokens":{output},"cacheReadTokens":50}},"totalNanoAiu":{billed}}}}}}}}}"#
            )
        };
        let start = r#"{"type":"session.start","data":{"context":{"cwd":"C:\\dev\\site"}}}"#;
        let log = [
            start.to_string(),
            shutdown("a", "2026-12-10T10:00:00Z", 100, 10, 1_000_000_000),
            shutdown("b", "2026-12-11T10:00:00Z", 180, 25, 3_000_000_000),
        ];
        check(
            Agent::Copilot,
            &[("s1/events.jsonl", &format!("{}\n", log.join("\n")))],
            &[
                ("claude-sonnet-4.5", "site", [50, 10, 50, 0], 0.01),
                ("claude-sonnet-4.5", "site", [80, 15, 0, 0], 0.02),
            ],
        );
    }

    #[test]
    fn copilot_requests_replace_the_shutdown_totals() {
        let request = r#"{"type":"session.usage_record","id":"r","timestamp":"2026-12-11T10:00:00Z","data":{"usage":{"model":"gpt-5","inputTokens":100,"outputTokens":10,"cacheReadTokens":40,"accounting":{"sourceSessionId":"s1","sequence":1},"copilotUsage":{"totalNanoAiu":2000000000}}}}"#;
        let shutdown = r#"{"type":"session.shutdown","id":"x","timestamp":"2026-12-11T11:00:00Z","data":{"modelMetrics":{"gpt-5":{"usage":{"inputTokens":100,"outputTokens":10}}}}}"#;
        check(
            Agent::Copilot,
            &[("s1/events.jsonl", &format!("{request}\n{shutdown}\n")), ("s2/events.jsonl", &format!("{request}\n"))],
            &[("gpt-5", "GitHub Copilot", [60, 10, 40, 0], 0.02)],
        );
    }

    #[test]
    fn grok_splits_turns_by_model() {
        let line = r#"{"timestamp":1796980000,"params":{"sessionId":"s","update":{"sessionUpdate":"turn_completed","usage":{"modelUsage":{"grok-4.5-build":{"inputTokens":100,"outputTokens":9,"cachedReadTokens":30,"cacheCreationTokens":10,"costUsdTicks":5000000000}}}},"_meta":{"eventId":"e1","agentTimestampMs":1796980000000}}}"#;
        check(
            Agent::Grok,
            &[("C%3A%5Cdev%5Csite/s/updates.jsonl", &format!("{line}\n"))],
            &[("grok-4.5-build", "site", [60, 9, 30, 10], 0.5)],
        );
    }

    #[test]
    fn pi_forks_count_once_and_compactions_use_the_model_of_the_session() {
        let log = [
            r#"{"type":"session","id":"s","cwd":"/home/u/site"}"#,
            r#"{"type":"message","id":"a","timestamp":"2026-12-11T10:00:00Z","message":{"role":"assistant","model":"gpt-5","usage":{"input":10,"output":1,"cacheRead":4,"cacheWrite":2,"cost":{"total":0.5}}}}"#,
            r#"{"type":"compaction","id":"b","timestamp":"2026-12-11T10:01:00Z","usage":{"input":3,"output":2}}"#,
        ]
        .join("\n");
        check(
            Agent::Pi,
            &[
                ("p/one.jsonl", &format!("{log}\n")),
                ("p/fork.jsonl", &format!("{log}\n")),
                ("p/subagent-artifacts/copy.jsonl", &format!("{}\n", log.replace("\"a\"", "\"z\""))),
            ],
            &[("gpt-5", "site", [10, 1, 4, 2], 0.5), ("gpt-5", "site", [3, 2, 0, 0], 0.0)],
        );
    }

    #[test]
    fn deepseek_reads_appended_frames_and_older_generations_once() {
        let log = [
            r#"{"type":"session","version":4,"id":"s","createdAt":1796980000000,"cwd":"/home/u/site"}"#,
            r#"{"type":"request/header","time":1796980000000,"data":{"header":{"config":{"model":"deepseek-v4-pro"}}}}"#,
            r#"{"type":"assistant/message","time":1796980001000,"data":{"usage":{"inputTokens":12,"outputTokens":3,"cacheReadTokens":80}}}"#,
        ]
        .map(|l| format!("{l}\n"));
        let last = r#"{"type":"assistant/attempt","time":1796980002000,"data":{"stream":[{"usage":{"inputTokens":1,"outputTokens":1}}]}}"#;
        let folder = Folder::new("deepseek-frames");
        folder.write("p/s/session.jsonl", &log.concat());
        let frame = |text: &str| {
            ruzstd::encoding::compress_to_vec(text.as_bytes(), ruzstd::encoding::CompressionLevel::Uncompressed)
        };
        let frames = [frame(&log.concat()), frame(&format!("{last}\n"))].concat();
        std::fs::write(folder.0.join("p/s/session.v2.jsonl.zstd"), frames).unwrap();
        let found: Vec<_> = scan(Agent::DeepSeek, folder.0.clone()).into_iter().map(|r| (r.0, r.1, r.2)).collect();
        let row = |tokens| ("deepseek-v4-pro".to_string(), "site".to_string(), tokens);
        assert_eq!(found, [row([12, 3, 80, 0]), row([1, 1, 0, 0])]);
    }

    #[test]
    fn whole_documents_are_read_again_without_repeating() {
        check(
            Agent::Droid,
            &[(
                "site/s.settings.json",
                r#"{"model":"custom:glm-5","providerLockTimestamp":"2026-12-11T10:00:00Z","tokenUsage":{"inputTokens":10,"outputTokens":4,"cacheReadTokens":7,"cacheCreationTokens":1,"thinkingTokens":2}}"#,
            )],
            &[("glm-5", "site", [10, 6, 7, 1], 0.0)],
        );
        check(
            Agent::Amp,
            &[(
                "T-1.json",
                r#"{"id":"T-1","messages":[{"role":"assistant","messageId":2,"usage":{"cacheReadInputTokens":90,"cacheCreationInputTokens":8}}],"usageLedger":{"events":[{"id":"e","timestamp":"2026-12-11T10:00:00Z","model":"claude-opus-5-5","toMessageId":2,"tokens":{"input":5,"output":6}}]}}"#,
            )],
            &[("claude-opus-5-5", "Amp", [5, 6, 90, 8], 0.0)],
        );
        check(
            Agent::Codebuff,
            &[(
                "site/chats/2026-12-11T10-00-00.000Z/chat-messages.json",
                r#"[{"variant":"user"},{"variant":"ai","id":"m","metadata":{"model":"claude-sonnet-5","usage":{"inputTokens":5,"outputTokens":6}}}]"#,
            )],
            &[("claude-sonnet-5", "site", [5, 6, 0, 0], 0.0)],
        );
        check(
            Agent::Cline,
            &[
                (
                    "tasks/t/ui_messages.json",
                    r#"[{"type":"say","say":"api_req_started","ts":1796980000000,"modelInfo":{"modelId":"claude-sonnet-5"},"text":"{\"tokensIn\":100,\"tokensOut\":25,\"cacheReads\":10,\"cacheWrites\":20,\"cost\":0.25}"},{"type":"say","say":"api_req_started","ts":1796980000001,"text":"{\"request\":\"…\"}"}]"#,
                ),
                (
                    "sessions/c/c.messages.json",
                    r#"{"messages":[{"role":"assistant","ts":1796981000000,"modelInfo":{"id":"gpt-5"},"metrics":{"inputTokens":100,"outputTokens":5,"cacheReadTokens":60,"cacheWriteTokens":0}}]}"#,
                ),
            ],
            &[("claude-sonnet-5", "Cline", [100, 25, 10, 20], 0.25), ("gpt-5", "Cline", [40, 5, 60, 0], 0.0)],
        );
    }

    #[test]
    fn openclaw_reads_its_logs_and_its_table_once() {
        let line = r#"{"type":"message","message":{"role":"assistant","usage":{"input":100,"output":50,"cost":{"total":1.5}},"timestamp":1796980000000}}"#;
        let model = r#"{"type":"model_change","modelId":"gpt-5"}"#;
        let folder = Folder::new("openclaw");
        folder.write("main/sessions/s.jsonl", &format!("{model}\n{line}\n"));
        std::fs::create_dir_all(folder.0.join("main/agent")).unwrap();
        let table = rusqlite::Connection::open(folder.0.join("main/agent/openclaw-agent.sqlite")).unwrap();
        table
            .execute_batch(
                "CREATE TABLE transcript_events (session_id TEXT NOT NULL, seq INTEGER NOT NULL,
                   event_json TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY (session_id, seq));",
            )
            .unwrap();
        let later = line.replace("1796980000000", "1796980500000");
        for (seq, event) in [model, line, &later].into_iter().enumerate() {
            let row = (seq as i64, event);
            table.execute("INSERT INTO transcript_events VALUES ('s', ?1, ?2, 1796980000000)", row).unwrap();
        }
        let row = ("gpt-5".to_string(), "OpenClaw".to_string(), [100, 50, 0, 0], 1.5);
        assert_eq!(scan(Agent::OpenClaw, folder.0.clone()), [row.clone(), row]);
        drop(table);
    }

    #[test]
    fn session_databases_are_read_with_the_columns_they_have() {
        let folder = Folder::new("tables");
        let create = |file: &str, sql: &str| {
            let path = folder.0.join(file);
            rusqlite::Connection::open(&path).unwrap().execute_batch(sql).unwrap();
            path
        };
        let goose = create(
            "goose.db",
            r#"CREATE TABLE sessions (id TEXT, model_config_json TEXT, created_at TIMESTAMP, input_tokens INTEGER,
                 output_tokens INTEGER, accumulated_input_tokens INTEGER, accumulated_output_tokens INTEGER, working_dir TEXT);
               INSERT INTO sessions VALUES ('s', '{"model_name":"gpt-5"}', '2026-12-11 10:00:00', 1, 1, 300, 40, 'C:\dev\site');
               INSERT INTO sessions VALUES ('t', NULL, '2026-12-11 10:00:00', 1, 1, 1, 1, '');"#,
        );
        assert_eq!(scan(Agent::Goose, goose), [("gpt-5".into(), "site".into(), [300, 40, 0, 0], 0.0)]);
        let hermes = create(
            "state.db",
            "CREATE TABLE sessions (id TEXT, model TEXT, started_at REAL, input_tokens INTEGER, output_tokens INTEGER,
               cache_read_tokens INTEGER, cache_write_tokens INTEGER, reasoning_tokens INTEGER,
               estimated_cost_usd REAL, actual_cost_usd REAL);
             INSERT INTO sessions VALUES ('s', 'hermes-5', 1796980000.5, 10, 5, 3, 2, 4, 0.75, NULL);",
        );
        assert_eq!(scan(Agent::Hermes, hermes), [("hermes-5".into(), "Hermes".into(), [10, 5, 3, 2], 0.75)]);
        let zcode = create(
            "db.sqlite",
            "CREATE TABLE session (id TEXT, directory TEXT);
             CREATE TABLE model_usage (id TEXT, session_id TEXT, started_at INTEGER, model_id TEXT, status TEXT,
               input_tokens INTEGER, output_tokens INTEGER, cache_read_input_tokens INTEGER);
             INSERT INTO session VALUES ('s', '/home/u/site');
             INSERT INTO model_usage VALUES ('a', 's', 1796980000000, 'glm-5', 'completed', 100, 5, 70);
             INSERT INTO model_usage VALUES ('b', 's', 1796980000000, 'glm-5', 'running', 100, 5, 70);",
        );
        assert_eq!(scan(Agent::ZCode, zcode), [("glm-5".into(), "site".into(), [30, 5, 70, 0], 0.0)]);
    }

    #[test]
    fn every_agent_of_the_catalog_has_a_place() {
        for &agent in Agent::catalog() {
            assert!(!places(agent).is_empty(), "{agent:?}");
        }
    }
}
