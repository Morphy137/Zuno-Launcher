//! Local token and cost usage of coding agents, read from the logs they already write. Nothing
//! leaves the PC and nothing here runs on its own: the app scans while the widget is placed.
//!
//! [`store::Store`] tails the logs, [`pricing`] prices each request with the embedded table and
//! [`report`] sums them into what the surfaces draw.

pub mod alerts;
#[cfg(windows)]
pub mod parse;
pub mod pricing;
pub mod report;
pub mod store;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Agent {
    ClaudeCode,
    Codex,
}

/// Models grouped the way the charts color them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Fable,
    Opus,
    Sonnet,
    Haiku,
    Gpt,
    Other,
}

impl Family {
    pub const ALL: [Family; 6] =
        [Family::Fable, Family::Opus, Family::Sonnet, Family::Haiku, Family::Gpt, Family::Other];

    pub fn of(model: &str) -> Self {
        if model.starts_with("gpt") || model.starts_with("codex") {
            Self::Gpt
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    /// Input not served from or written to the cache.
    pub input: u64,
    pub output: u64,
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
        Self { input: self.input, output: self.output, ..Self::default() }
    }

    pub fn add(&mut self, other: &Tokens) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.cache_write_long = self.cache_write_long.saturating_add(other.cache_write_long);
    }

    /// Field by field: repeated log lines of one request only ever grow.
    pub fn max(self, other: Tokens) -> Self {
        Self {
            input: self.input.max(other.input),
            output: self.output.max(other.output),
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_sums_saturate() {
        let huge = Tokens { input: u64::MAX, output: u64::MAX, cache_read: 1, cache_write: 1, cache_write_long: 1 };
        assert_eq!(huge.total(), u64::MAX);
        assert_eq!(huge.prompt(), u64::MAX);
        let mut sum = huge;
        sum.add(&huge);
        assert_eq!((sum.input, sum.cache_read), (u64::MAX, 2));
    }
}
