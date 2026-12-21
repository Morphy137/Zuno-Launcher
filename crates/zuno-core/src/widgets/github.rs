//! Settings of the GitHub widget, as stored in the config. Always compiled, so a build without
//! the `github` feature keeps the entry untouched; the API, parsing and notifications live in
//! [`crate::github`]. The token is never here: it lives in Windows Credential Manager.

use serde::{Deserialize, Serialize};

use super::quiet::QuietHours;

/// What the dock well shows next to the avatars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockShows {
    #[default]
    ReviewsCi,
    Reviews,
    Ci,
}

/// Span of the contribution graph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Graph {
    Months3,
    #[default]
    Months6,
    Year,
}

impl Graph {
    pub const ALL: [Graph; 3] = [Graph::Months3, Graph::Months6, Graph::Year];

    pub fn weeks(self) -> usize {
        match self {
            Graph::Months3 => 13,
            Graph::Months6 => 26,
            Graph::Year => 53,
        }
    }
}

/// Where the token comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Auth {
    /// A token pasted in settings, kept in Credential Manager.
    #[default]
    Token,
    /// `gh auth token`, asked of the GitHub CLI and kept in memory only.
    Cli,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Repo {
    /// `owner/name`.
    pub name: String,
    pub enabled: bool,
}

impl Default for Repo {
    fn default() -> Self {
        Self { name: String::new(), enabled: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GithubSettings {
    pub auth: Auth,
    /// Seconds between refreshes.
    pub refresh_secs: u32,
    pub dock: DockShows,
    pub show_reviews: bool,
    /// Only reviews asked of me, not of one of my teams.
    pub direct_only: bool,
    pub review_drafts: bool,
    pub show_mine: bool,
    pub ready_first: bool,
    pub mine_drafts: bool,
    pub show_run: bool,
    /// Workflow file (`ci.yml`) the latest run is of; empty: any.
    pub workflow: String,
    pub only_my_branches: bool,
    pub show_issues: bool,
    pub show_graph: bool,
    pub graph: Graph,
    /// Repositories the user switched on or off (the others follow `also_contributed`).
    pub repos: Vec<Repo>,
    /// Also watch repositories I contribute to but did not list.
    pub also_contributed: bool,
    pub notify_ci_fails: bool,
    pub notify_review_requested: bool,
    pub notify_changes_requested: bool,
    pub notify_approved: bool,
    pub notify_merged: bool,
    pub quiet: Option<QuietHours>,
}

impl GithubSettings {
    pub const REFRESH_SECS: [u32; 5] = [60, 120, 300, 600, 900];

    /// Whether PRs of `repo` count: listed repositories follow their toggle, the others the
    /// "also watch" option.
    pub fn watches(&self, repo: &str) -> bool {
        match self.repos.iter().find(|r| r.name.eq_ignore_ascii_case(repo)) {
            Some(listed) => listed.enabled,
            None => self.also_contributed || self.repos.is_empty(),
        }
    }

    pub fn any_notification(&self) -> bool {
        self.notify_ci_fails
            || self.notify_review_requested
            || self.notify_changes_requested
            || self.notify_approved
            || self.notify_merged
    }
}

impl Default for GithubSettings {
    fn default() -> Self {
        Self {
            auth: Auth::default(),
            refresh_secs: 120,
            dock: DockShows::default(),
            show_reviews: true,
            direct_only: true,
            review_drafts: false,
            show_mine: true,
            ready_first: true,
            mine_drafts: false,
            show_run: true,
            workflow: String::new(),
            only_my_branches: true,
            show_issues: true,
            show_graph: true,
            graph: Graph::default(),
            repos: Vec::new(),
            also_contributed: false,
            notify_ci_fails: true,
            notify_review_requested: true,
            notify_changes_requested: true,
            notify_approved: true,
            notify_merged: false,
            quiet: Some(QuietHours::PRESETS[0]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watched_repositories_follow_their_toggle_then_the_also_option() {
        let mut settings = GithubSettings::default();
        assert!(settings.watches("octo-dev/anything"), "nothing listed yet: everything");
        settings.repos = vec![
            Repo { name: "octo-dev/zuno".into(), enabled: true },
            Repo { name: "octo-dev/dotfiles".into(), enabled: false },
        ];
        assert!(settings.watches("Octo-Dev/Zuno") && !settings.watches("octo-dev/dotfiles"));
        assert!(!settings.watches("someone/else"));
        settings.also_contributed = true;
        assert!(settings.watches("someone/else") && !settings.watches("octo-dev/dotfiles"));
    }

    #[test]
    fn defaults_fill_missing_options() {
        let settings: GithubSettings = serde_json::from_str(r#"{ "refreshSecs": 300, "graph": "year" }"#).unwrap();
        assert_eq!((settings.refresh_secs, settings.graph.weeks()), (300, 53));
        assert!(settings.show_reviews && settings.notify_ci_fails && !settings.notify_merged);
        assert_eq!(settings.auth, Auth::Token);
    }
}
