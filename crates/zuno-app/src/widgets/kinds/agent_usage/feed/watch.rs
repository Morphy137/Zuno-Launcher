//! One blocking Windows wait for all enabled log trees and individual export files.
use std::{
    collections::BTreeMap,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
            FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW,
            FindNextChangeNotification,
        },
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
    },
    core::HSTRING,
};
use zuno_core::{
    agent_usage::{others, store::Roots},
    catalog::CatalogCache,
    widgets::AgentUsageSettings,
};

/// An agent at work writes every second or so, and a reading of a long history costs some 75 ms of
/// one core: often enough to feel live, rare enough to be about half a percent of it.
const QUIET: Duration = Duration::from_secs(2);
const MAX_WAIT: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_secs(60);

pub(super) struct Watch(Arc<OwnedHandle>);

impl Drop for Watch {
    fn drop(&mut self) {
        // The worker owns a second reference until it has left the wait.
        unsafe {
            let _ = SetEvent(HANDLE(self.0.as_raw_handle()));
        }
    }
}

impl Watch {
    pub(super) fn start(settings: AgentUsageSettings, tx: async_channel::Sender<()>) -> Option<Self> {
        let stop = unsafe { CreateEventW(None, true, false, None).ok()? };
        let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(stop.0) });
        let worker = stop.clone();
        std::thread::Builder::new()
            .name("usage-watch".into())
            .spawn(move || {
                let roots = Roots::of_user(&settings);
                let claude =
                    settings.claude.then(CatalogCache::default_dir).flatten().map(|dir| dir.join("claude-limits.json"));
                run(worker, sources(roots, claude), tx);
            })
            .ok()?;
        Some(Self(stop))
    }
}

#[derive(Default)]
struct Source {
    recursive: bool,
    files: Vec<PathBuf>,
}

fn sources(roots: Roots, claude: Option<PathBuf>) -> BTreeMap<PathBuf, Source> {
    let mut dirs = BTreeMap::<PathBuf, Source>::new();
    let (databases, logs): (Vec<_>, Vec<_>) =
        roots.others.into_iter().partition(|(agent, _)| others::is_database(*agent));
    let native = [roots.claude, roots.codex, roots.gemini].into_iter().flatten();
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

type Stamp = Option<(u64, SystemTime)>;
fn stamp(file: &Path) -> Stamp {
    let meta = file.metadata().ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

struct Directory {
    handle: HANDLE,
    files: Vec<(PathBuf, Stamp)>,
}

impl Directory {
    fn open(path: &Path, source: &Source) -> Option<Self> {
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE
            | FILE_NOTIFY_CHANGE_SIZE;
        let handle = unsafe { FindFirstChangeNotificationW(&HSTRING::from(path), source.recursive, filter).ok()? };
        // Never rescan when writing our own snapshot, or when SQLite only touches its shared memory.
        let files = if source.recursive {
            vec![]
        } else {
            source.files.iter().map(|file| (file.clone(), stamp(file))).collect()
        };
        Some(Self { handle, files })
    }

    fn changed(&mut self) -> bool {
        let mut changed = self.files.is_empty();
        for (file, last) in &mut self.files {
            let current = stamp(file);
            changed |= *last != current;
            *last = current;
        }
        changed
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        unsafe {
            let _ = FindCloseChangeNotification(self.handle);
        }
    }
}

fn run(stop: Arc<OwnedHandle>, mut missing: BTreeMap<PathBuf, Source>, tx: async_channel::Sender<()>) {
    let mut handles = vec![HANDLE(stop.as_raw_handle())];
    let mut dirs = Vec::new();
    let mut retry = Instant::now();
    let mut first = None;
    let mut deadline = None;
    loop {
        let now = Instant::now();
        if now >= retry {
            missing.retain(|path, source| {
                let Some(dir) = Directory::open(path, source) else { return true };
                handles.push(dir.handle);
                dirs.push(dir);
                false
            });
            retry = now + RETRY;
        }
        if deadline.is_some_and(|due| now >= due) {
            if tx.try_send(()).is_err_and(|e| e.is_closed()) {
                return;
            }
            first = None;
            deadline = None;
        }
        let until = deadline.into_iter().chain((!missing.is_empty()).then_some(retry)).min();
        let wait = until.map_or(INFINITE, |at| at.saturating_duration_since(now).as_millis() as u32 + 1);
        let event = unsafe { WaitForMultipleObjects(&handles, false, wait) };
        if event == WAIT_TIMEOUT {
            continue;
        }
        if event == WAIT_OBJECT_0 {
            return;
        }
        let Some(dir) = dirs.get_mut((event.0 - WAIT_OBJECT_0.0 - 1) as usize) else { return };
        if unsafe { FindNextChangeNotification(dir.handle) }.is_err() {
            return;
        }
        if dir.changed() {
            let now = Instant::now();
            deadline = Some((now + QUIET).min(*first.get_or_insert(now) + MAX_WAIT));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc};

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

    #[test]
    fn dropping_watch_interrupts_the_blocking_wait() {
        let stop = unsafe { CreateEventW(None, true, false, None).unwrap() };
        let watch = Watch(Arc::new(unsafe { OwnedHandle::from_raw_handle(stop.0) }));
        let worker = watch.0.clone();
        let (done, rx) = mpsc::channel();
        let (tx, _events) = async_channel::bounded(1);
        std::thread::spawn(move || {
            run(worker, BTreeMap::new(), tx);
            done.send(()).unwrap();
        });
        drop(watch);
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
    }
}
