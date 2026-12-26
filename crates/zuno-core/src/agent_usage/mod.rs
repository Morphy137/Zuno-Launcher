//! Local token and cost usage of coding agents, read from the logs they already write. Nothing
//! leaves the PC and nothing here runs on its own: the app scans while the widget is placed.
//!
//! [`store::Store`] tails the logs, [`pricing`] prices each request with the embedded table and
//! [`report`] sums them into what the surfaces draw.

pub mod alerts;
pub mod cache;
#[cfg(windows)]
mod databases;
pub mod limits;
#[cfg(windows)]
mod opencode;
#[cfg(windows)]
pub mod others;
#[cfg(windows)]
pub mod parse;
pub mod pricing;
pub mod report;
pub mod store;
#[cfg(windows)]
mod telemetry;
pub mod views;

use serde::{Deserialize, Serialize};

use crate::widgets::AgentUsageSettings;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Agent {
    ClaudeCode,
    Codex,
    OpenCode,
    GeminiCli,
    Antigravity,
    Copilot,
    Qwen,
    Kimi,
    Grok,
    DeepSeek,
    Cline,
    Kilo,
    Amp,
    Droid,
    Goose,
    Pi,
    OpenClaw,
    Hermes,
    ZCode,
    Codebuff,
}

impl Agent {
    pub const ALL: [Agent; 20] = [
        Agent::ClaudeCode,
        Agent::Codex,
        Agent::OpenCode,
        Agent::GeminiCli,
        Agent::Antigravity,
        Agent::Copilot,
        Agent::Qwen,
        Agent::Kimi,
        Agent::Grok,
        Agent::DeepSeek,
        Agent::Cline,
        Agent::Kilo,
        Agent::Amp,
        Agent::Droid,
        Agent::Goose,
        Agent::Pi,
        Agent::OpenClaw,
        Agent::Hermes,
        Agent::ZCode,
        Agent::Codebuff,
    ];

    /// The ones read only once the user adds them from the catalog.
    pub fn catalog() -> &'static [Agent] {
        &Self::ALL[5..]
    }

    pub fn name(self) -> &'static str {
        match self {
            Agent::ClaudeCode => "Claude Code",
            Agent::Codex => "Codex",
            Agent::OpenCode => "OpenCode",
            Agent::GeminiCli => "Gemini CLI",
            Agent::Antigravity => "Antigravity",
            Agent::Copilot => "GitHub Copilot",
            Agent::Qwen => "Qwen Code",
            Agent::Kimi => "Kimi Code",
            Agent::Grok => "Grok",
            Agent::DeepSeek => "DeepSeek",
            Agent::Cline => "Cline",
            Agent::Kilo => "Kilo Code",
            Agent::Amp => "Amp",
            Agent::Droid => "Droid",
            Agent::Goose => "Goose",
            Agent::Pi => "Pi",
            Agent::OpenClaw => "OpenClaw",
            Agent::Hermes => "Hermes",
            Agent::ZCode => "ZCode",
            Agent::Codebuff => "Codebuff",
        }
    }

    /// How the settings store an agent added from the catalog.
    pub fn id(self) -> &'static str {
        match self {
            Agent::ClaudeCode => "claudeCode",
            Agent::Codex => "codex",
            Agent::OpenCode => "openCode",
            Agent::GeminiCli => "geminiCli",
            Agent::Antigravity => "antigravity",
            Agent::Copilot => "copilot",
            Agent::Qwen => "qwen",
            Agent::Kimi => "kimi",
            Agent::Grok => "grok",
            Agent::DeepSeek => "deepSeek",
            Agent::Cline => "cline",
            Agent::Kilo => "kilo",
            Agent::Amp => "amp",
            Agent::Droid => "droid",
            Agent::Goose => "goose",
            Agent::Pi => "pi",
            Agent::OpenClaw => "openClaw",
            Agent::Hermes => "hermes",
            Agent::ZCode => "zCode",
            Agent::Codebuff => "codebuff",
        }
    }

    /// Whether the settings read this agent's logs.
    pub fn is_on(self, settings: &AgentUsageSettings) -> bool {
        match self {
            Agent::ClaudeCode => settings.claude,
            Agent::Codex => settings.codex,
            Agent::OpenCode => settings.opencode,
            Agent::GeminiCli => settings.gemini,
            Agent::Antigravity => settings.antigravity,
            added => settings.more.iter().any(|id| id == added.id()),
        }
    }
}

/// Models grouped the way the charts color them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    Fable,
    Opus,
    Sonnet,
    Haiku,
    Gpt,
    Gemini,
    Other,
}

impl Family {
    pub const ALL: [Family; 7] =
        [Family::Fable, Family::Opus, Family::Sonnet, Family::Haiku, Family::Gpt, Family::Gemini, Family::Other];

    pub fn of(model: &str) -> Self {
        let model = model_name(model);
        if model.starts_with("gpt") || model.starts_with("codex") {
            Self::Gpt
        } else if model.starts_with("gemini") {
            Self::Gemini
        } else if model.contains("fable") || model.contains("mythos") {
            Self::Fable
        } else if model.contains("opus") {
            Self::Opus
        } else if model.contains("sonnet") {
            Self::Sonnet
        } else if model.contains("haiku") {
            Self::Haiku
        } else {
            Self::Other
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// A model id without the provider routing prefix (`openrouter/anthropic/claude-sonnet-4.5`), and
/// with Claude versions spelled the way Anthropic names them (`claude-sonnet-4-5`).
pub fn model_name(model: &str) -> std::borrow::Cow<'_, str> {
    let name = model.rsplit('/').next().unwrap_or(model);
    if name.starts_with("claude-") && name.contains('.') { name.replace('.', "-").into() } else { name.into() }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tokens {
    /// Input not served from or written to the cache.
    pub input: u64,
    pub output: u64,
    /// Subset of output tokens, never added to totals separately.
    pub reasoning: u64,
    pub cache_read: u64,
    /// Written to the short-lived cache.
    pub cache_write: u64,
    /// Written to the long-lived cache (priced higher).
    pub cache_write_long: u64,
}

impl Tokens {
    pub fn total(&self) -> u64 {
        self.prompt().saturating_add(self.output)
    }

    /// Everything sent to the model.
    pub fn prompt(&self) -> u64 {
        self.input
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_write)
            .saturating_add(self.cache_write_long)
    }

    pub fn without_cache(self) -> Self {
        Self { input: self.input, output: self.output, reasoning: self.reasoning, ..Self::default() }
    }

    pub fn add(&mut self, other: &Tokens) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.reasoning = self.reasoning.saturating_add(other.reasoning);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.cache_write_long = self.cache_write_long.saturating_add(other.cache_write_long);
    }

    /// Field by field: repeated log lines of one request only ever grow.
    pub fn max(self, other: Tokens) -> Self {
        Self {
            input: self.input.max(other.input),
            output: self.output.max(other.output),
            reasoning: self.reasoning.max(other.reasoning),
            cache_read: self.cache_read.max(other.cache_read),
            cache_write: self.cache_write.max(other.cache_write),
            cache_write_long: self.cache_write_long.max(other.cache_write_long),
        }
    }
}

/// One request to a model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    pub agent: Agent,
    /// Unix seconds.
    pub at: i64,
    /// Seconds since 1970-01-01 on the local clock.
    pub local: i64,
    /// Index into [`store::Names::models`].
    pub model: u32,
    pub session: u32,
    pub project: u32,
    pub tokens: Tokens,
    /// What the agent itself said the request cost (USD); 0 when it did not say.
    pub reported: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_the_serialized_names() {
        for (index, agent) in Agent::ALL.into_iter().enumerate() {
            assert_eq!(agent as usize, index);
            assert_eq!(serde_json::to_value(agent).unwrap(), agent.id());
        }
    }

    #[test]
    fn token_sums_saturate() {
        let huge = Tokens {
            input: u64::MAX,
            output: u64::MAX,
            reasoning: 0,
            cache_read: 1,
            cache_write: 1,
            cache_write_long: 1,
        };
        assert_eq!(huge.total(), u64::MAX);
        assert_eq!(huge.prompt(), u64::MAX);
        let mut sum = huge;
        sum.add(&huge);
        assert_eq!((sum.input, sum.cache_read), (u64::MAX, 2));
    }

    #[test]
    fn routed_and_dotted_model_ids_find_their_family() {
        assert_eq!(model_name("openrouter/anthropic/claude-sonnet-4.5"), "claude-sonnet-4-5");
        assert_eq!(model_name("gpt-5.6-sol"), "gpt-5.6-sol");
        assert_eq!(Family::of("openai/gpt-5.5"), Family::Gpt);
        assert_eq!(Family::of("gemini-3.1-pro-preview"), Family::Gemini);
        assert_eq!(Family::of("google/gemini-4-carbon"), Family::Gemini);
        assert_eq!(Family::of("anthropic/claude-opus-5-5"), Family::Opus);
        assert_eq!(Family::of("kimi-k2"), Family::Other);
    }
}
