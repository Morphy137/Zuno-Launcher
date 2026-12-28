//! The log trees and single export files of every enabled agent.
use std::{path::PathBuf, time::Duration};

use zuno_core::{
    agent_usage::{others, store::Roots},
    catalog::CatalogCache,
    widgets::AgentUsageSettings,
};

pub(super) use crate::watch::trees::Watch;
use crate::watch::trees::{Pace, Sources};

/// An agent at work writes every second or so, and a reading of a long history costs some 75 ms of
/// one core: often enough to feel live, rare enough to be about half a percent of it.
const PACE: Pace = Pace { quiet: Duration::from_secs(2), max_wait: Duration::from_secs(15) };

pub(super) fn start(settings: AgentUsageSettings, tx: async_channel::Sender<()>) -> Option<Watch> {
    let of_user = move || {
        let roots = Roots::of_user(&settings);
        let claude =
            settings.claude.then(CatalogCache::default_dir).flatten().map(|dir| dir.join("claude-limits.json"));
        sources(roots, claude)
    };
    Watch::start("usage-watch", PACE, of_user, (), tx)
}

fn sources(roots: Roots, claude: Option<PathBuf>) -> Sources {
    let mut dirs = Sources::new();
    let (databases, logs): (Vec<_>, Vec<_>) =
        roots.others.into_iter().partition(|(agent, _)| others::is_database(*agent));
    let native = [roots.claude, roots.codex, roots.gemini, roots.conversations].into_iter().flatten();
    for dir in native.chain(logs.into_iter().map(|(_, dir)| dir)) {
        dirs.entry(dir).or_default().recursive = true;
    }
    let with_wal = |file: PathBuf| {
        let mut wal = file.as_os_str().to_owned();
        wal.push("-wal");
        [file, PathBuf::from(wal)]
    };
    let databases = roots.opencode.into_iter().chain(databases.into_iter().map(|(_, file)| file)).flat_map(with_wal);
    for file in [roots.claude_telemetry, roots.gemini_telemetry, roots.antigravity, claude]
        .into_iter()
        .flatten()
        .chain(databases)
    {
        if let Some(dir) = file.parent() {
            dirs.entry(dir.to_owned()).or_default().files.push(file);
        }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use std::fs;

    use windows::Win32::{
        Foundation::WAIT_OBJECT_0, Storage::FileSystem::FindNextChangeNotification,
        System::Threading::WaitForMultipleObjects,
    };

    use super::*;
    use crate::watch::trees::Directory;

    #[test]
    fn watches_native_and_export_paths_across_source_changes() {
        let root = std::env::temp_dir();
        let usage = root.join("usage");
        let roots = Roots {
            claude: Some(root.join("projects")),
            gemini: Some(root.join("tmp")),
            conversations: Some(root.join("conversations")),
            claude_telemetry: Some(usage.join("claude.jsonl")),
            gemini_telemetry: Some(usage.join("gemini.jsonl")),
            antigravity: Some(usage.join("antigravity.jsonl")),
            ..Roots::default()
        };
        let watched = sources(roots, None);
        for tree in ["projects", "tmp", "conversations"] {
            assert!(watched[&root.join(tree)].recursive);
        }
        assert_eq!(watched[&usage].files.len(), 3);
    }

    #[test]
    fn notifications_filter_cache_files_and_include_wal_and_nested_logs() {
        let root = std::env::temp_dir().join(format!("zuno-watch-{}-{}", std::process::id(), super::super::unix_now()));
        let nested = root.join("sessions/2026/01");
        fs::create_dir_all(&nested).unwrap();
        let sources = sources(
            Roots {
                codex: Some(root.join("sessions")),
                opencode: Some(root.join("opencode.db")),
                antigravity: Some(root.join("usage/antigravity.jsonl")),
                ..Roots::default()
            },
            Some(root.join("claude-limits.json")),
        );
        assert!(Directory::open(&root.join("usage"), &sources[&root.join("usage")]).is_none());
        assert!(!root.join("usage").exists());
        let mut dir = Directory::open(&root, &sources[&root]).unwrap();
        let mut logs = Directory::open(&root.join("sessions"), &sources[&root.join("sessions")]).unwrap();
        let write = |dir: &mut Directory, file: PathBuf| {
            fs::write(file, b"fixture").unwrap();
            assert_eq!(unsafe { WaitForMultipleObjects(&[dir.handle], false, 2000) }, WAIT_OBJECT_0);
            unsafe { FindNextChangeNotification(dir.handle) }.unwrap();
            dir.changed()
        };
        assert!(!write(&mut dir, root.join("agent-usage-snapshot.json")));
        assert!(!write(&mut dir, root.join("opencode.db-shm")));
        assert!(write(&mut dir, root.join("opencode.db-wal")));
        assert!(write(&mut dir, root.join("claude-limits.json")));
        assert!(write(&mut logs, nested.join("rollout.jsonl")));
        drop((logs, dir));
        fs::remove_dir_all(root).unwrap();
    }
}
