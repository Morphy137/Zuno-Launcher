//! When a change is worth a toast: a service going down, degrading or recovering, only after N
//! failed checks in a row for the user's own URLs, and never during quiet hours.

use std::collections::HashMap;

use super::Health;
use crate::widgets::{QuietHours, ServiceStatusSettings, quiet::is_quiet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Down,
    Degraded,
    Recovered,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The incident's own title, for an official page.
    pub detail: String,
}

#[derive(Clone, Copy, Default)]
struct Track {
    /// The state the last alert (or the first reading) settled on.
    confirmed: Health,
    last: Health,
    streak: u32,
}

/// Per-service state between readings. Lives in memory: a restart starts quiet.
#[derive(Default)]
pub struct Tracker {
    tracks: HashMap<String, Track>,
}

/// The rules of the settings an observation is judged by.
#[derive(Clone, Copy)]
pub struct Rules {
    pub down: bool,
    pub degraded: bool,
    pub recovered: bool,
    pub quiet: Option<QuietHours>,
}

impl Rules {
    pub fn of(settings: &ServiceStatusSettings) -> Self {
        Self {
            down: settings.alert_down,
            degraded: settings.alert_degraded,
            recovered: settings.alert_recovered,
            quiet: settings.quiet,
        }
    }
}

impl Tracker {
    /// Notes a reading of `id`. `confirm` is how many equal readings in a row make a change real
    /// (1 for an official page, the user's "only after N failed checks" for a URL). An `Unknown`
    /// reading (our own network failed) changes nothing.
    pub fn observe(&mut self, id: &str, health: Health, confirm: u32, rules: Rules, minute: u16) -> Option<Kind> {
        if health == Health::Unknown {
            return None;
        }
        let track = self.tracks.entry(id.to_string()).or_default();
        track.streak = if track.last == health { track.streak + 1 } else { 1 };
        track.last = health;
        if track.confirmed == health || track.streak < confirm.max(1) {
            return None;
        }
        let before = std::mem::replace(&mut track.confirmed, health);
        let kind = match health {
            Health::Down => Kind::Down,
            Health::Degraded => Kind::Degraded,
            // Coming back from nothing known is not a recovery.
            Health::Up if before.is_problem() => Kind::Recovered,
            _ => return None,
        };
        let wanted = match kind {
            Kind::Down => rules.down,
            Kind::Degraded => rules.degraded,
            Kind::Recovered => rules.recovered,
        };
        (wanted && !is_quiet(rules.quiet, minute)).then_some(kind)
    }

    pub fn forget(&mut self, id: &str) {
        self.tracks.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: Rules = Rules { down: true, degraded: true, recovered: true, quiet: None };

    #[test]
    fn a_change_alerts_once_and_recovery_follows() {
        let mut t = Tracker::default();
        assert_eq!(t.observe("a", Health::Up, 1, RULES, 600), None, "a first healthy reading is silent");
        assert_eq!(t.observe("a", Health::Up, 1, RULES, 600), None);
        assert_eq!(t.observe("a", Health::Degraded, 1, RULES, 600), Some(Kind::Degraded));
        assert_eq!(t.observe("a", Health::Degraded, 1, RULES, 600), None, "no repeat");
        assert_eq!(t.observe("a", Health::Down, 1, RULES, 600), Some(Kind::Down));
        assert_eq!(t.observe("a", Health::Up, 1, RULES, 600), Some(Kind::Recovered));
    }

    #[test]
    fn a_url_needs_n_failed_checks_in_a_row() {
        let mut t = Tracker::default();
        t.observe("u", Health::Up, 2, RULES, 0);
        t.observe("u", Health::Up, 2, RULES, 0);
        assert_eq!(t.observe("u", Health::Down, 2, RULES, 0), None);
        assert_eq!(t.observe("u", Health::Up, 2, RULES, 0), None, "one failure between successes never counts");
        assert_eq!(t.observe("u", Health::Down, 2, RULES, 0), None);
        assert_eq!(t.observe("u", Health::Down, 2, RULES, 0), Some(Kind::Down));
    }

    #[test]
    fn unknown_readings_and_switched_off_rules_stay_silent() {
        let mut t = Tracker::default();
        t.observe("a", Health::Up, 1, RULES, 0);
        assert_eq!(t.observe("a", Health::Unknown, 1, RULES, 0), None);
        let quiet = Rules { recovered: false, ..RULES };
        assert_eq!(t.observe("a", Health::Down, 1, quiet, 0), Some(Kind::Down));
        assert_eq!(t.observe("a", Health::Up, 1, quiet, 0), None, "recovered is off");
        assert_eq!(t.observe("a", Health::Down, 1, quiet, 0), Some(Kind::Down));
    }

    #[test]
    fn quiet_hours_swallow_the_alert_without_queueing_it() {
        let mut t = Tracker::default();
        let night = Rules { quiet: Some(QuietHours { start: 22 * 60, end: 8 * 60 }), ..RULES };
        t.observe("a", Health::Up, 1, night, 23 * 60);
        assert_eq!(t.observe("a", Health::Down, 1, night, 23 * 60), None);
        assert_eq!(t.observe("a", Health::Down, 1, night, 9 * 60), None, "the change was already settled");
        assert_eq!(t.observe("a", Health::Up, 1, night, 9 * 60), Some(Kind::Recovered));
    }
}
