//! Agents widget: live coding-agent sessions and their permission requests.
//!
//! Claude Code calls `zuno.exe --agent-hook <event>` from the hooks Zuno installs in its settings
//! ([`install`]). That helper ([`helper`]) hands the event to the running Zuno over a named pipe
//! ([`pipe`]) and, for a permission request, waits for the answer the rules ([`rules`]) or the
//! user give. When Zuno is not running the helper prints nothing and the agent behaves as usual.
//! What each agent writes on disk is read too, never changed: Claude Code's session list and
//! transcripts ([`claude`], so its sessions show without hooks), Codex's session files ([`codex`])
//! and OpenCode's database ([`opencode`]). The session model ([`sessions`]) is UI-agnostic; the
//! app draws it.

pub mod claude;
pub mod codex;
pub mod helper;
pub mod install;
pub mod native;
pub mod opencode;
pub mod pipe;
pub mod process;
pub mod protocol;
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
    Gemini,
    OpenCode,
}

impl Agent {
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Codex => "Codex",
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
    #[test]
    fn project_names_take_the_last_folder() {
        assert_eq!(super::project_name(r"C:\code\zuno-launcher\"), "zuno-launcher");
        assert_eq!(super::project_name("/home/u/api"), "api");
        assert_eq!(super::project_name(""), "");
    }
}
