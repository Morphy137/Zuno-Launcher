//! Daily results of the user's own URLs, kept for the uptime bars: per URL and local day how many
//! checks ran and how many failed. Small (one record per URL per day, 90 days), written
//! atomically and rarely.

use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{Day, Health, Series};

/// Days kept.
pub const KEEP: i64 = 90;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayStat {
    pub checks: u32,
    pub failures: u32,
    /// Sum of the latencies of the successful checks, milliseconds.
    pub latency: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    /// URL id → day (days since 1970-01-01) → stats.
    urls: BTreeMap<String, BTreeMap<i64, DayStat>>,
}

impl History {
    /// Notes a check of `id` on local day `day`.
    pub fn record(&mut self, id: &str, day: i64, up: bool, latency_ms: u32) {
        let days = self.urls.entry(id.to_string()).or_default();
        let stat = days.entry(day).or_default();
        stat.checks += 1;
        if up {
            stat.latency += u64::from(latency_ms);
        } else {
            stat.failures += 1;
        }
        let oldest = day - KEEP;
        days.retain(|d, _| *d > oldest);
    }

    /// Forgets URLs that are no longer configured.
    pub fn retain(&mut self, ids: &[&str]) {
        self.urls.retain(|id, _| ids.contains(&id.as_str()));
    }

    /// The bars (a day with failures is down once more than a fifth of its checks failed, else
    /// degraded; no checks leaves it unknown) and the uptime over `days` ending on `today`.
    pub fn series(&self, id: &str, today: i64, days: usize) -> Series {
        let Some(stats) = self.urls.get(id) else { return Series::empty(days) };
        let first = today - days as i64 + 1;
        let (mut checks, mut failures) = (0u64, 0u64);
        let bars = (first..=today)
            .map(|day| {
                let health = match stats.get(&day) {
                    None => Health::Unknown,
                    Some(s) if s.failures == 0 => Health::Up,
                    Some(s) if s.failures * 5 > s.checks => Health::Down,
                    Some(_) => Health::Degraded,
                };
                if let Some(s) = stats.get(&day) {
                    checks += u64::from(s.checks);
                    failures += u64::from(s.failures);
                }
                Day { health }
            })
            .collect();
        Series { days: bars, uptime: (checks > 0).then(|| 100.0 * (1.0 - failures as f32 / checks as f32)) }
    }

    /// Mean latency of the successful checks of `day`.
    pub fn latency(&self, id: &str, day: i64) -> Option<u32> {
        let stat = self.urls.get(id)?.get(&day)?;
        let ok = u64::from(stat.checks - stat.failures);
        (ok > 0).then(|| (stat.latency / ok) as u32)
    }
}

/// `%LOCALAPPDATA%\Zuno\service-status.json`, following the isolation tag like the other state.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Zuno").join("service-status.json"))
}

pub fn load(path: &std::path::Path) -> History {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save(path: &std::path::Path, history: &History) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::fsutil::write_atomic(path, &serde_json::to_vec(history).map_err(std::io::Error::other)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_become_bars_and_the_uptime_counts_checks() {
        let mut history = History::default();
        for _ in 0..10 {
            history.record("a", 100, true, 100);
        }
        for i in 0..10 {
            history.record("a", 101, i != 0, 50);
        }
        for i in 0..10 {
            history.record("a", 102, i > 3, 50);
        }
        let series = history.series("a", 102, 4);
        let health: Vec<Health> = series.days.iter().map(|d| d.health).collect();
        assert_eq!(health, [Health::Unknown, Health::Up, Health::Degraded, Health::Down]);
        let uptime = series.uptime.unwrap();
        assert!((uptime - 100.0 * (1.0 - 5.0 / 30.0)).abs() < 0.01, "{uptime}");
        assert_eq!(history.latency("a", 100), Some(100));
        assert_eq!(history.series("missing", 102, 3), Series::empty(3));
    }

    #[test]
    fn old_days_and_removed_urls_are_dropped() {
        let mut history = History::default();
        history.record("a", 1, true, 1);
        history.record("a", 1 + KEEP + 5, true, 1);
        assert_eq!(
            history
                .series("a", 1 + KEEP + 5, KEEP as usize + 10)
                .days
                .iter()
                .filter(|d| d.health == Health::Up)
                .count(),
            1
        );
        history.retain(&["b"]);
        assert_eq!(history, History::default());
    }

    #[test]
    fn it_round_trips_through_a_file() {
        let dir = std::env::temp_dir().join(format!("zuno-status-{}", std::process::id()));
        let path = dir.join("service-status.json");
        let mut history = History::default();
        history.record("a", 5, false, 0);
        save(&path, &history).unwrap();
        assert_eq!(load(&path), history);
        assert_eq!(load(&dir.join("none.json")), History::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
