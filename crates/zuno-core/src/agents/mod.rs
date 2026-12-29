//! Agents widget: live coding-agent sessions and their permission requests.
//!
//! Claude Code calls `zuno.exe --agent-hook <event>` from the hooks Zuno installs in its settings
//! ([`install`]). That helper ([`helper`]) hands the event to the running Zuno over a named pipe
//! ([`pipe`]) and, for a permission request, waits for the answer the rules ([`rules`]) or the
//! user give. When Zuno is not running the helper prints nothing and the agent behaves as usual.
//! What each agent writes on disk is read too, never changed: Claude Code's session list and
//! transcripts ([`claude`], so its sessions show without hooks), Codex's session files ([`codex`])
//! and the databases of Antigravity ([`antigravity`]) and OpenCode ([`opencode`]). The session model
//! ([`sessions`]) is UI-agnostic; the app draws it.

pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod helper;
pub mod install;
pub mod native;
pub mod opencode;
pub mod pipe;
pub mod process;
pub mod protocol;
pub mod questions;
pub mod rules;
pub mod sessions;
mod tail;

use serde::{Deserialize, Serialize};

/// An agent the widget follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Agent {
    Claude,
    Codex,
    Antigravity,
    Gemini,
    OpenCode,
}

impl Agent {
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Codex => "Codex",
            Agent::Antigravity => "Antigravity",
            Agent::Gemini => "Gemini CLI",
            Agent::OpenCode => "OpenCode",
        }
    }
}

/// Seconds since the Unix epoch.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The user's home folder.
pub(crate) fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from)
}

/// The last component of a path written with either separator (`C:\code\zuno` → `zuno`).
pub fn project_name(cwd: &str) -> String {
    cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().to_string()
}

/// Whether Gemini CLI is installed: its command is on the `PATH` (other Google tools also create
/// `~/.gemini`, so the folder alone says nothing).
pub fn gemini_installed() -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path)
        .any(|dir| ["gemini.cmd", "gemini.exe", "gemini.ps1"].iter().any(|name| dir.join(name).is_file()))
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "agent-usage")]
    #[test]
    fn simultaneous_clients_stay_distinct_in_both_widgets() {
        use super::{Agent, antigravity, claude, codex, sessions::Sessions};
        use crate::{
            agent_usage::{
                Agent as Provider,
                store::{Roots, Store},
            },
            widgets::AgentUsageSettings,
        };
        use std::fs;

        let dir = crate::fsutil::TempDir::new("three-clients");
        let claude = dir.0.join("claude");
        let projects = claude.join("projects");
        let codex = dir.0.join("codex");
        let day = codex.join("2025/01/01");
        let conversations = dir.0.join("conversations");
        for folder in [&projects.join("demo"), &day, &conversations] {
            fs::create_dir_all(folder).unwrap();
        }
        // Same project, session and response IDs across independent providers.
        let now = 1_735_689_600;
        fs::write(projects.join("demo/test.jsonl"), concat!(
            r#"{"type":"user","timestamp":"2025-01-01T00:00:00Z","sessionId":"test","cwd":"/w/Zuno","message":{"content":"Begin"}}"#, "\n",
            r#"{"type":"assistant","timestamp":"2025-01-01T00:00:00Z","sessionId":"test","cwd":"/w/Zuno","message":{"id":"reply","model":"claude","stop_reason":"tool_use","usage":{"output_tokens":2}}}"#, "\n"
        )).unwrap();
        fs::write(day.join("rollout-test.jsonl"), concat!(
            r#"{"type":"session_meta","payload":{"id":"test","cwd":"/w/Zuno"}}"#, "\n",
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#, "\n",
            r#"{"type":"token_usage_record","timestamp":"2025-01-01T00:00:00Z","payload":{"thread_id":"test","response_id":"reply","model":"codex","usage":{"output_tokens":3}}}"#, "\n"
        )).unwrap();
        crate::antigravity::fixture(&conversations, now);
        rusqlite::Connection::open(conversations.join("test.db"))
            .unwrap()
            .execute("INSERT INTO steps SELECT 2, 14, 3, metadata FROM steps", [])
            .unwrap();

        let mut live = Sessions::default();
        for (agent, found) in [
            (Agent::Claude, claude::Reader::default().read(&claude, &[], now)),
            (Agent::Codex, codex::Reader::default().read(&codex, now)),
            (Agent::Antigravity, antigravity::Reader::default().read(&conversations, now)),
        ] {
            assert!(live.merge(&found, agent, None).is_empty());
            assert!(live.get(agent, "test").is_some());
        }
        assert_eq!(live.counts(), (3, 0, 0));

        let roots = Roots {
            claude: Some(projects),
            claude_telemetry: Some(dir.0.join("absent.jsonl")),
            codex: Some(codex),
            conversations: Some(conversations),
            ..Default::default()
        };
        let settings = AgentUsageSettings { claude_telemetry: true, antigravity: true, ..Default::default() };
        let mut store = Store::new(|at| at);
        for _ in 0..2 {
            store.scan(&roots, now);
            let data = store.snapshot(&settings, now);
            assert_eq!(data.today.totals.sessions, 3);
            assert_eq!(data.today.totals.tokens, 45);
            assert_eq!(data.fallback, [Provider::ClaudeCode]);
        }
    }

    #[test]
    fn project_names_take_the_last_folder() {
        assert_eq!(super::project_name(r"C:\code\zuno-launcher\"), "zuno-launcher");
        assert_eq!(super::project_name("/home/u/api"), "api");
        assert_eq!(super::project_name(""), "");
    }
}
