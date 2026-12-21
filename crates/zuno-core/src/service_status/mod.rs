//! The Service status widget's model: what a Statuspage-based status page says
//! ([`statuspage`]), how a user's own URL is judged ([`probe`]), the daily history behind the
//! uptime bars ([`history`]) and when a change is worth a toast ([`alerts`]).

pub mod alerts;
pub mod history;
pub mod probe;
pub mod statuspage;

use serde::{Deserialize, Serialize};

/// How a service is doing, worst last so `max` picks the worst.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Health {
    /// Not checked yet, or the check could not tell (our network is down).
    #[default]
    Unknown,
    Up,
    Degraded,
    Down,
}

impl Health {
    pub fn is_problem(self) -> bool {
        matches!(self, Health::Degraded | Health::Down)
    }
}

/// The last reading of one service, official or the user's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub health: Health,
    /// The page's own words ("All Systems Operational"); empty for a URL.
    pub description: String,
    /// What is wrong, worst first.
    pub incidents: Vec<Incident>,
    /// Page name from the page itself (`Claude`).
    pub page_name: String,
    /// A URL's last answer time, milliseconds.
    pub latency_ms: Option<u32>,
    /// A URL's last status code (0: no answer).
    pub status_code: Option<u16>,
    /// Unix seconds of the check.
    pub checked_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Incident {
    pub id: String,
    pub name: String,
    pub health: Health,
    /// Statuspage's own phase: investigating, identified, monitoring, resolved...
    pub phase: String,
    pub started: i64,
    pub resolved: Option<i64>,
    /// Names of the affected components.
    pub components: Vec<String>,
    pub link: String,
    /// What it takes from the uptime, as Statuspage counts it.
    pub outages: Vec<Outage>,
}

/// A stretch of an incident that counts against the uptime: a major outage fully (`weight` 1),
/// a partial one by 0.3, degraded performance not at all. `end` is `None` while it lasts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outage {
    pub start: i64,
    pub end: Option<i64>,
    pub weight: f32,
}

/// A day of the uptime bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Day {
    pub health: Health,
}

/// The bars and uptime of one service over a range.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    /// Oldest first, one per day, ending today.
    pub days: Vec<Day>,
    /// Percent over the range; `None` without data.
    pub uptime: Option<f32>,
}

impl Series {
    pub fn empty(days: usize) -> Self {
        Self { days: vec![Day::default(); days], uptime: None }
    }
}
