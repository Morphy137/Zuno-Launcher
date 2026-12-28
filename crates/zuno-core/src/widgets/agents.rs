//! Settings of the Agents widget, as stored in the config. Always compiled, so a build without the
//! `agents` feature keeps the entry untouched; the hook protocol, rules engine and session model
//! live in [`crate::agents`].

use serde::{Deserialize, Serialize};

/// What happens to a request of a category.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    Allow,
    #[default]
    Ask,
    Deny,
}

/// The kinds of permission request the rules tell apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    ReadFiles,
    RunTests,
    EditFiles,
    OtherCommands,
    Network,
    Destructive,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::ReadFiles,
        Category::RunTests,
        Category::EditFiles,
        Category::OtherCommands,
        Category::Network,
        Category::Destructive,
    ];

    /// Stable key (i18n, element ids).
    pub fn key(self) -> &'static str {
        match self {
            Category::ReadFiles => "readFiles",
            Category::RunTests => "runTests",
            Category::EditFiles => "editFiles",
            Category::OtherCommands => "otherCommands",
            Category::Network => "network",
            Category::Destructive => "destructive",
        }
    }
}

/// One rule per category; the design's defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rules {
    pub read_files: Rule,
    pub run_tests: Rule,
    pub edit_files: Rule,
    pub other_commands: Rule,
    pub network: Rule,
    pub destructive: Rule,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            read_files: Rule::Allow,
            run_tests: Rule::Allow,
            edit_files: Rule::Ask,
            other_commands: Rule::Ask,
            network: Rule::Ask,
            destructive: Rule::Deny,
        }
    }
}

impl Rules {
    pub fn get(&self, category: Category) -> Rule {
        match category {
            Category::ReadFiles => self.read_files,
            Category::RunTests => self.run_tests,
            Category::EditFiles => self.edit_files,
            Category::OtherCommands => self.other_commands,
            Category::Network => self.network,
            Category::Destructive => self.destructive,
        }
    }

    pub fn set(&mut self, category: Category, rule: Rule) {
        let slot = match category {
            Category::ReadFiles => &mut self.read_files,
            Category::RunTests => &mut self.run_tests,
            Category::EditFiles => &mut self.edit_files,
            Category::OtherCommands => &mut self.other_commands,
            Category::Network => &mut self.network,
            Category::Destructive => &mut self.destructive,
        };
        *slot = rule;
    }
}

/// Where a request the rules leave to a person is answered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Requests {
    /// Zuno asks in the widget (dock, panel, desktop).
    #[default]
    Widget,
    /// The agent asks in its own terminal; Zuno only applies Allow and Deny rules.
    Terminal,
}

/// Which session the dock well follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockShows {
    /// Waiting for an answer first, then working, then finished.
    #[default]
    MostUrgent,
    /// The session that changed last.
    Latest,
    Hidden,
}

/// What an unanswered request becomes when the wait runs out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Then {
    #[default]
    Deny,
    /// The agent asks in its terminal as if Zuno were not there.
    AskInTerminal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentsSettings {
    pub claude: bool,
    pub codex: bool,
    pub antigravity: bool,
    pub gemini: bool,
    pub open_code: bool,
    pub requests: Requests,
    pub dock: DockShows,
    pub sound: bool,
    pub notify_done: bool,
    pub rules: Rules,
    /// Seconds an asked request waits for an answer.
    pub timeout_secs: u32,
    pub then: Then,
    pub show_command: bool,
    pub show_diff: bool,
    pub group_by_project: bool,
    pub show_tokens: bool,
    /// Minutes a finished session stays listed.
    pub keep_minutes: u32,
    pub open_on_click: bool,
}

impl Default for AgentsSettings {
    fn default() -> Self {
        Self {
            claude: true,
            codex: true,
            antigravity: false,
            gemini: false,
            open_code: true,
            requests: Requests::Widget,
            dock: DockShows::MostUrgent,
            sound: true,
            notify_done: true,
            rules: Rules::default(),
            timeout_secs: 120,
            then: Then::Deny,
            show_command: true,
            show_diff: true,
            group_by_project: true,
            show_tokens: false,
            keep_minutes: 10,
            open_on_click: true,
        }
    }
}

impl AgentsSettings {
    /// Choices of "If nobody answers in", seconds.
    pub const TIMEOUTS: [u32; 5] = [30, 60, 120, 300, 600];
    /// Choices of "Keep finished sessions for", minutes.
    pub const KEEP: [u32; 5] = [1, 5, 10, 30, 60];
}

/// "Opus 5.6", "GPT-6.1 Terra": a model id as people say it.
pub fn model_label(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model).split('[').next().unwrap_or(model);
    let mut words: Vec<String> = Vec::new();
    for part in name.trim_start_matches("claude-").split('-') {
        let digits = part.bytes().all(|b| b.is_ascii_digit());
        if digits && part.len() >= 6 {
            // A release date.
            continue;
        }
        match words.last_mut() {
            Some(last) if digits && last.bytes().all(|b| b.is_ascii_digit()) => {
                last.push('.');
                last.push_str(part);
            }
            Some(last) if last == "GPT" => {
                last.push('-');
                last.push_str(part);
            }
            _ if part == "gpt" => words.push("GPT".into()),
            _ => {
                let mut chars = part.chars();
                words.push(chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default());
            }
        }
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_design_and_fill_missing_fields() {
        let settings: AgentsSettings = serde_json::from_str(r#"{ "sound": false }"#).unwrap();
        assert!(!settings.sound);
        assert_eq!(settings.rules.get(Category::ReadFiles), Rule::Allow);
        assert_eq!(settings.rules.get(Category::Destructive), Rule::Deny);
        assert_eq!(settings.rules.get(Category::EditFiles), Rule::Ask);
        assert_eq!(settings.timeout_secs, 120);
        assert_eq!(settings.keep_minutes, 10);
    }

    #[test]
    fn rules_set_and_get_round_trip() {
        let mut rules = Rules::default();
        for category in Category::ALL {
            rules.set(category, Rule::Deny);
            assert_eq!(rules.get(category), Rule::Deny);
        }
    }

    #[test]
    fn models_read_as_people_say_them() {
        for (id, label) in [
            ("claude-opus-5-6", "Opus 5.6"),
            ("claude-opus-5-6[1m]", "Opus 5.6"),
            ("claude-haiku-4-5-20251001", "Haiku 4.5"),
            ("gpt-6.1-terra", "GPT-6.1 Terra"),
            ("anthropic/claude-sonnet-5", "Sonnet 5"),
            ("gemini-3.8-flash", "Gemini 3.8 Flash"),
            ("", ""),
        ] {
            assert_eq!(model_label(id), label);
        }
    }
}
