//! The last reading, kept on disk so the surfaces have icons, names and totals to show while the
//! first one after a restart is taken.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Options, Snapshot, Sort, Usage, order};

/// Bumped when [`Snapshot`] changes shape; older files are then ignored.
const FORMAT: u32 = 1;
/// Background programs kept: more than any surface lists.
const BACKGROUND: usize = 12;

#[derive(Serialize, Deserialize)]
struct Saved {
    format: u32,
    snapshot: Snapshot,
}

pub fn file() -> Option<PathBuf> {
    crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("open-apps-snapshot.json"))
}

/// What the surfaces could show of `snapshot`: no processes nor windows, which mean nothing to
/// another run, and no charts, which would join two moments apart.
fn trimmed(snapshot: &Snapshot, options: &Options) -> Snapshot {
    let still = |usage: &Usage| Usage { processes: Vec::new(), window: None, history: Vec::new(), ..usage.clone() };
    let mut background: Vec<&Usage> = snapshot.behind(options).collect();
    order(&mut background, Sort::Usage);
    let mut system = snapshot.system.clone();
    system.cpu_history.clear();
    system.gpu_history.clear();
    Snapshot {
        reading: 0,
        restored: true,
        system,
        apps: snapshot.open(options).map(still).collect(),
        background: background.into_iter().take(BACKGROUND).map(still).collect(),
    }
}

pub fn load(file: &Path) -> Option<Snapshot> {
    let saved: Saved = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    (saved.format == FORMAT).then_some(Snapshot { restored: true, ..saved.snapshot })
}

/// Replaces the file whole, so a crash never leaves half a reading.
pub fn save(file: &Path, snapshot: &Snapshot, options: &Options) {
    let saved = Saved { format: FORMAT, snapshot: trimmed(snapshot, options) };
    let Ok(json) = serde_json::to_vec(&saved) else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = crate::fsutil::write_atomic(file, &json);
}

#[cfg(test)]
mod tests {
    use super::{
        super::{ProcessRef, System},
        *,
    };

    #[test]
    fn a_reading_comes_back_without_what_belongs_to_its_run() {
        let usage = |name: &str, system: bool| Usage {
            key: name.into(),
            name: name.into(),
            exe: format!("{name}.exe"),
            icon: Some("stem".into()),
            window: Some(7),
            processes: vec![ProcessRef { pid: 4, created: 9 }],
            memory: 1 << 30,
            history: vec![1.0],
            system,
            ..Usage::default()
        };
        let snapshot = Snapshot {
            reading: 41,
            system: System {
                cpu: Some(12.5),
                memory_used: 5,
                memory_total: 10,
                cpu_history: vec![1.0],
                ..System::default()
            },
            apps: vec![usage("Editor", false)],
            background: vec![usage("svchost", true), usage("Sync", false)],
            ..Snapshot::default()
        };
        let file = std::env::temp_dir().join(format!("zuno-open-apps-{}.json", std::process::id()));
        save(&file, &snapshot, &Options::default());
        let back = load(&file).unwrap();
        assert!(back.restored && back.reading == 0 && back.system.cpu == Some(12.5));
        assert!(back.system.cpu_history.is_empty());
        let editor = &back.apps[0];
        assert_eq!((editor.icon.as_deref(), editor.memory), (Some("stem"), 1 << 30));
        assert!(editor.window.is_none() && editor.processes.is_empty() && editor.history.is_empty());
        assert_eq!(back.background.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), ["Sync"]);
        std::fs::write(&file, "{\"format\":0}").unwrap();
        assert!(load(&file).is_none());
        let _ = std::fs::remove_file(file);
    }
}
