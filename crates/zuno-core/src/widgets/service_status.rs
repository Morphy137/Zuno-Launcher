//! Settings of the Service status widget, as stored in the config. Always compiled, so a build
//! without the `service-status` feature keeps the entry untouched; the checks themselves live in
//! [`crate::service_status`].

use serde::{Deserialize, Serialize};

use super::quiet::QuietHours;

/// When the dock shows the widget's well.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockShows {
    /// Only while a service has a problem.
    #[default]
    Incidents,
    Always,
    Never,
}

/// A Statuspage-based status page (`<host>/api/v2/summary.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Official {
    pub id: String,
    /// Empty: the page's own name.
    pub name: String,
    /// Base address, e.g. `https://status.claude.com`.
    pub url: String,
    pub enabled: bool,
}

impl Default for Official {
    fn default() -> Self {
        Self { id: String::new(), name: String::new(), url: String::new(), enabled: true }
    }
}

impl Official {
    fn seed(id: &str, name: &str, url: &str, enabled: bool) -> Self {
        Self { id: id.into(), name: name.into(), url: url.into(), enabled }
    }

    /// `status.claude.com`.
    pub fn host(&self) -> &str {
        self.url.split("://").nth(1).unwrap_or(&self.url).trim_end_matches('/')
    }

    /// The summary document's address.
    pub fn summary_url(&self) -> String {
        format!("{}/api/v2/summary.json", self.url.trim_end_matches('/'))
    }

    pub fn incidents_url(&self) -> String {
        format!("{}/api/v2/incidents.json", self.url.trim_end_matches('/'))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    #[default]
    Get,
    Head,
}

/// One of the user's own URLs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UrlCheck {
    pub id: String,
    pub name: String,
    pub url: String,
    pub method: Method,
    pub expect_status: u16,
    pub timeout_secs: u32,
    pub interval_secs: u32,
    /// Text the page must contain (empty: not checked; needs GET).
    pub contains: String,
}

impl Default for UrlCheck {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            url: String::new(),
            method: Method::Get,
            expect_status: 200,
            timeout_secs: 5,
            interval_secs: 60,
            contains: String::new(),
        }
    }
}

impl UrlCheck {
    /// The name shown: its own, else the address without scheme.
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            self.url.split("://").nth(1).unwrap_or(&self.url).trim_end_matches('/').to_string()
        } else {
            self.name.trim().to_string()
        }
    }

    /// "GET · expects 200 · every 1 min" parts: method, status and the interval in seconds.
    pub fn is_valid(&self) -> bool {
        crate::net::http::parse_url(&self.url).is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServiceStatusSettings {
    /// Seconds between checks of the official pages.
    pub check_secs: u32,
    pub dock: DockShows,
    /// Days of history the bars and the uptime cover.
    pub range_days: u32,
    pub services: Vec<Official>,
    pub urls: Vec<UrlCheck>,
    pub alert_down: bool,
    pub alert_degraded: bool,
    pub alert_recovered: bool,
    /// Failed checks in a row before one of the user's URLs counts as down.
    pub after_failures: u32,
    pub quiet: Option<QuietHours>,
}

impl ServiceStatusSettings {
    pub const CHECK_SECS: [u32; 5] = [30, 60, 120, 300, 600];
    pub const RANGE_DAYS: [u32; 3] = [7, 30, 90];
    pub const AFTER_FAILURES: [u32; 4] = [1, 2, 3, 5];

    pub fn any_alert(&self) -> bool {
        self.alert_down || self.alert_degraded || self.alert_recovered
    }

    pub fn enabled_services(&self) -> impl Iterator<Item = &Official> {
        self.services.iter().filter(|s| s.enabled)
    }

    /// An id no entry uses, for a new service or URL.
    pub fn next_id(&self, prefix: &str) -> String {
        let used = |id: &str| self.services.iter().any(|s| s.id == id) || self.urls.iter().any(|u| u.id == id);
        (1..).map(|n| format!("{prefix}{n}")).find(|id| !used(id)).unwrap_or_default()
    }
}

impl Default for ServiceStatusSettings {
    fn default() -> Self {
        Self {
            check_secs: 60,
            dock: DockShows::default(),
            range_days: 30,
            services: vec![
                Official::seed("claude", "Claude", "https://status.claude.com", true),
                Official::seed("github", "GitHub", "https://www.githubstatus.com", true),
                Official::seed("discord", "Discord", "https://discordstatus.com", true),
                Official::seed("openai", "OpenAI", "https://status.openai.com", true),
                Official::seed("cloudflare", "Cloudflare", "https://www.cloudflarestatus.com", false),
            ],
            urls: Vec::new(),
            alert_down: true,
            alert_degraded: true,
            alert_recovered: false,
            after_failures: 2,
            quiet: Some(QuietHours::PRESETS[0]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_seed_the_four_official_pages_and_cloudflare_off() {
        let settings = ServiceStatusSettings::default();
        let on: Vec<&str> = settings.enabled_services().map(|s| s.id.as_str()).collect();
        assert_eq!(on, ["claude", "github", "discord", "openai"]);
        assert_eq!(settings.services[4].host(), "www.cloudflarestatus.com");
        assert_eq!(settings.services[0].summary_url(), "https://status.claude.com/api/v2/summary.json");
        assert!(settings.any_alert());
    }

    #[test]
    fn partial_entries_and_new_ids_are_filled_in() {
        let settings: ServiceStatusSettings = serde_json::from_str(
            r#"{ "urls": [ { "id": "url1", "url": "https://my-site.dev", "method": "HEAD" } ], "afterFailures": 3 }"#,
        )
        .unwrap();
        assert_eq!(settings.urls[0].expect_status, 200);
        assert_eq!(settings.urls[0].method, Method::Head);
        assert_eq!(settings.urls[0].label(), "my-site.dev");
        assert_eq!(settings.services.len(), 5, "missing lists get their defaults");
        assert_eq!(settings.next_id("url"), "url2");
        assert_eq!(settings.next_id("svc"), "svc1");
    }
}
