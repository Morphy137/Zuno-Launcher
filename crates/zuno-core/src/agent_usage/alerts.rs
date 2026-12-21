//! When the widget notifies. Alerts only tell; nothing is ever capped or blocked.

use serde::{Deserialize, Serialize};

use super::report::{Snapshot, weekday};
use crate::widgets::agent_usage::{AgentUsageSettings, Range};

/// A spike is an hour that costs this many times the average active hour of the last 14 days.
const SPIKE_FACTOR: f64 = 3.0;
/// Hours cheaper than this are never a spike (USD).
const SPIKE_FLOOR: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    DailyLimit { spent: f64, limit: f64 },
    Spike { last_hour: f64, usual: f64 },
    WeeklySummary { cost: f64, tokens: u64, sessions: usize },
}

/// What was already sent, kept across restarts so no alert repeats. Days since 1970-01-01.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sent {
    pub daily_limit: i64,
    pub spike: i64,
    pub weekly: i64,
}

impl Sent {
    fn file() -> Option<std::path::PathBuf> {
        crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("agent-usage-alerts.json"))
    }

    pub fn load() -> Self {
        Self::file()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(file) = Self::file() {
            self.save_to(&file);
        }
    }

    /// Creates the folder and replaces the file whole, so a crash never leaves half a record.
    fn save_to(&self, file: &std::path::Path) {
        let Ok(json) = serde_json::to_vec(self) else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::fsutil::write_atomic(file, &json);
    }
}

/// The alerts due now; marks them sent.
pub fn due(snapshot: &Snapshot, settings: &AgentUsageSettings, usual_hour: f64, sent: &mut Sent) -> Vec<Alert> {
    let today = snapshot.ordinal;
    let mut alerts = Vec::new();
    let spent = snapshot.today.totals.cost;
    if settings.alert_daily && sent.daily_limit != today && spent > settings.daily_limit {
        sent.daily_limit = today;
        alerts.push(Alert::DailyLimit { spent, limit: settings.daily_limit });
    }
    let last_hour = snapshot.today.last_hour;
    if settings.alert_spike
        && sent.spike != today
        && usual_hour > 0.0
        && last_hour > SPIKE_FLOOR.max(usual_hour * SPIKE_FACTOR)
    {
        sent.spike = today;
        alerts.push(Alert::Spike { last_hour, usual: usual_hour });
    }
    if settings.alert_weekly {
        // The latest scheduled moment that has passed; a Zuno that was off sends it on start.
        let behind = (weekday(today) as i64 - i64::from(settings.weekly_day)).rem_euclid(7);
        let behind = if behind == 0 && snapshot.today.hour < usize::from(settings.weekly_hour) { 7 } else { behind };
        let scheduled = today - behind;
        if sent.weekly == 0 {
            // Turned on just now: start with the next one.
            sent.weekly = scheduled;
        } else if sent.weekly < scheduled {
            sent.weekly = scheduled;
            let week = &snapshot.report(Range::Week).totals;
            alerts.push(Alert::WeeklySummary { cost: week.cost, tokens: week.tokens, sessions: week.sessions });
        }
    }
    alerts
}

/// Average cost of an hour with usage over the days before today.
pub fn usual_hour(records: impl Iterator<Item = (i64, f64)>, today: i64) -> f64 {
    let mut hours = std::collections::HashMap::<i64, f64>::new();
    for (local, cost) in records {
        if (today - 14..today).contains(&local.div_euclid(86_400)) {
            *hours.entry(local.div_euclid(3600)).or_default() += cost;
        }
    }
    if hours.is_empty() { 0.0 } else { hours.values().sum::<f64>() / hours.len() as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Friday.
    const TODAY: i64 = 20_798;

    fn snapshot(spent: f64, last_hour: f64, hour: usize, ordinal: i64) -> Snapshot {
        let mut snap = Snapshot { ordinal, ..Snapshot::default() };
        snap.today.totals.cost = spent;
        snap.today.last_hour = last_hour;
        snap.today.hour = hour;
        snap
    }

    #[test]
    fn saving_creates_the_folder_and_round_trips() {
        let tmp = crate::fsutil::TempDir::new("usage-alerts");
        let file = tmp.0.join("not").join("yet").join("alerts.json");
        let sent = Sent { daily_limit: 3, spike: 4, weekly: 5 };
        sent.save_to(&file);
        assert_eq!(serde_json::from_slice::<Sent>(&std::fs::read(&file).unwrap()).unwrap(), sent);
        assert!(!file.with_extension("tmp").exists());
    }

    #[test]
    fn limit_and_spike_fire_once_a_day() {
        let settings = AgentUsageSettings { alert_daily: true, alert_spike: true, ..AgentUsageSettings::default() };
        let mut sent = Sent::default();
        let first = due(&snapshot(12.0, 7.0, 10, TODAY), &settings, 1.0, &mut sent);
        assert_eq!(first.len(), 2);
        assert!(due(&snapshot(20.0, 9.0, 11, TODAY), &settings, 1.0, &mut sent).is_empty());
        assert_eq!(due(&snapshot(11.0, 1.9, 9, TODAY + 1), &settings, 0.1, &mut sent).len(), 1);
        assert!(due(&snapshot(1.0, 9.0, 9, TODAY + 2), &settings, 0.0, &mut sent).is_empty());
    }

    #[test]
    fn the_weekly_summary_waits_for_its_day_and_hour() {
        // Monday 09:00.
        let settings = AgentUsageSettings { alert_weekly: true, ..AgentUsageSettings::default() };
        let mut sent = Sent::default();
        let monday = TODAY + 3;
        assert!(due(&snapshot(0.0, 0.0, 12, TODAY), &settings, 0.0, &mut sent).is_empty());
        assert!(due(&snapshot(0.0, 0.0, 8, monday), &settings, 0.0, &mut sent).is_empty());
        let sent_now = due(&snapshot(0.0, 0.0, 9, monday), &settings, 0.0, &mut sent);
        assert!(matches!(sent_now.as_slice(), [Alert::WeeklySummary { .. }]));
        assert!(due(&snapshot(0.0, 0.0, 10, monday + 1), &settings, 0.0, &mut sent).is_empty());
        // Off over the next Monday: sent on the following start.
        assert_eq!(due(&snapshot(0.0, 0.0, 8, monday + 9), &settings, 0.0, &mut sent).len(), 1);
    }

    #[test]
    fn usual_hour_averages_active_hours_before_today() {
        let day = 86_400;
        let records = [
            (TODAY * day - day, 1.0),
            (TODAY * day - day + 60, 1.0),
            (TODAY * day - 2 * day, 4.0),
            (TODAY * day + 60, 100.0),
        ];
        assert_eq!(usual_hour(records.into_iter(), TODAY), 3.0);
    }
}
