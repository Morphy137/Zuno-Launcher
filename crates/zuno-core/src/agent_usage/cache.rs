//! The last snapshot, kept on disk so the surfaces show numbers right after a restart instead of
//! waiting for the first scan of every log.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    Agent,
    report::{Snapshot, Today},
};
use crate::widgets::AgentUsageSettings;

/// Bumped when [`Snapshot`] changes shape; older files are then ignored.
const FORMAT: u32 = 4;

/// The settings a snapshot depends on: one summed with others is not shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Basis {
    agents: Vec<Agent>,
    count_cache: bool,
    claude_telemetry: bool,
    gemini_telemetry: bool,
}

impl Basis {
    pub fn of(settings: &AgentUsageSettings) -> Self {
        Self {
            agents: Agent::ALL.into_iter().filter(|a| a.is_on(settings)).collect(),
            count_cache: settings.count_cache,
            claude_telemetry: settings.claude_telemetry,
            gemini_telemetry: settings.gemini_telemetry,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    format: u32,
    basis: Basis,
    snapshot: Snapshot,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedRef<'a> {
    format: u32,
    basis: &'a Basis,
    snapshot: &'a Snapshot,
}

pub fn file() -> Option<PathBuf> {
    crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("agent-usage-snapshot.json"))
}

/// The snapshot saved for `basis`. One from an earlier day keeps its ranges but not its today,
/// which starts empty at `hour` (local, 0..24) until the next scan.
pub fn load(file: &Path, basis: &Basis, today: i64, hour: usize) -> Option<Snapshot> {
    let saved: Saved = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    if saved.format != FORMAT || saved.basis != *basis {
        return None;
    }
    let mut snapshot = saved.snapshot;
    if snapshot.ordinal != today {
        snapshot.today = Today { hour: hour.min(23), ..Today::default() };
    }
    Some(snapshot)
}

/// Replaces the file whole, so a crash never leaves half a snapshot.
pub fn save(file: &Path, basis: &Basis, snapshot: &Snapshot) {
    let saved = SavedRef { format: FORMAT, basis, snapshot };
    let Ok(json) = serde_json::to_vec(&saved) else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = crate::fsutil::write_atomic(file, &json);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_usage::report::{Report, Totals};

    fn snapshot() -> Snapshot {
        let mut snapshot = Snapshot { ordinal: 20_798, agents: vec![Agent::OpenCode], ..Snapshot::default() };
        snapshot.today.totals = Totals { cost: 2.5, tokens: 1_000, sessions: 1, ..Totals::default() };
        snapshot.today.hour = 12;
        snapshot.reports[1] = Report { cache_hit: 0.5, ..Report::default() };
        snapshot
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("zuno-usage-cache-{name}-{}.json", std::process::id()))
    }

    #[test]
    fn a_saved_snapshot_comes_back_for_the_same_settings_only() {
        let file = temp("basis");
        let settings = AgentUsageSettings::default();
        let basis = Basis::of(&settings);
        save(&file, &basis, &snapshot());
        assert_eq!(load(&file, &basis, 20_798, 12), Some(snapshot()));
        let alternate = Basis::of(&AgentUsageSettings { claude_telemetry: true, ..settings.clone() });
        assert_eq!(load(&file, &alternate, 20_798, 12), None);
        let fewer = Basis::of(&AgentUsageSettings { codex: false, ..settings.clone() });
        assert_eq!(load(&file, &fewer, 20_798, 12), None);
        let uncached = Basis::of(&AgentUsageSettings { count_cache: false, ..settings });
        assert_eq!(load(&file, &uncached, 20_798, 12), None);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_snapshot_of_an_earlier_day_starts_today_empty() {
        let file = temp("day");
        let basis = Basis::of(&AgentUsageSettings::default());
        save(&file, &basis, &snapshot());
        let next = load(&file, &basis, 20_799, 8).unwrap();
        assert_eq!(next.today, Today { hour: 8, ..Today::default() });
        assert_eq!(next.reports, snapshot().reports);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn broken_or_older_files_are_ignored() {
        let file = temp("broken");
        let basis = Basis::of(&AgentUsageSettings::default());
        std::fs::write(&file, "{ not json").unwrap();
        assert_eq!(load(&file, &basis, 0, 0), None);
        std::fs::write(&file, r#"{"format":0}"#).unwrap();
        assert_eq!(load(&file, &basis, 0, 0), None);
        assert_eq!(load(&temp("missing"), &basis, 0, 0), None);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn snapshot_stays_compact_and_round_trips_on_a_small_stack() {
        assert!(std::mem::size_of::<Today>() <= 512, "Today grew to {} bytes", std::mem::size_of::<Today>());
        assert!(std::mem::size_of::<Snapshot>() <= 1024, "Snapshot grew to {} bytes", std::mem::size_of::<Snapshot>());

        let handle = std::thread::Builder::new()
            .name("small-stack-snapshot".into())
            .stack_size(512 * 1024)
            .spawn(|| {
                let file = temp("small-stack");
                let settings = AgentUsageSettings::default();
                let basis = Basis::of(&settings);
                let snap = crate::agent_usage::report::snapshot(
                    &[],
                    &crate::agent_usage::store::Names::default(),
                    &settings,
                    20_798 * 86_400 + 12 * 3600,
                    20_798 * 86_400 + 12 * 3600,
                );
                save(&file, &basis, &snap);
                let loaded = load(&file, &basis, 20_798, 12);
                let _ = std::fs::remove_file(file);
                assert_eq!(loaded, Some(snap));
            })
            .expect("spawn small-stack thread");
        handle.join().expect("small-stack thread panicked or overflowed");
    }

    #[test]
    fn invalid_hours_or_reports_lengths_are_rejected() {
        let file = temp("bad-lengths");
        let basis = Basis::of(&AgentUsageSettings::default());
        save(&file, &basis, &snapshot());
        let raw = std::fs::read_to_string(&file).unwrap();

        let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        value["snapshot"]["today"]["hours"].as_array_mut().unwrap().pop();
        std::fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(load(&file, &basis, 20_798, 12), None);

        let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        value["snapshot"]["reports"].as_array_mut().unwrap().pop();
        std::fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(load(&file, &basis, 20_798, 12), None);

        let _ = std::fs::remove_file(file);
    }
}
