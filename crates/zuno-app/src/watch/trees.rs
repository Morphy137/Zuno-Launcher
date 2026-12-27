//! One blocking Windows wait for a set of log folders and single files: nothing runs while nothing
//! is written. A file its writer keeps open without flushing is not reported by Windows.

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

/// How often folders that do not exist yet are looked for.
const RETRY: Duration = Duration::from_secs(60);

/// When a burst of writes is told: once it goes quiet, at the latest `max_wait` after it began.
#[derive(Clone, Copy)]
pub struct Pace {
    pub quiet: Duration,
    pub max_wait: Duration,
}

/// What to watch in a folder: all of it (`recursive`), or only `files` when there are any.
#[derive(Default)]
pub struct Source {
    pub recursive: bool,
    pub files: Vec<PathBuf>,
}

pub type Sources = BTreeMap<PathBuf, Source>;

/// Watches until it is dropped.
pub struct Watch(Arc<OwnedHandle>);

impl Drop for Watch {
    fn drop(&mut self) {
        // The worker owns a second reference until it has left the wait.
        unsafe {
            let _ = SetEvent(HANDLE(self.0.as_raw_handle()));
        }
    }
}

impl Watch {
    /// Sends `message` on `tx` after every burst of writes. `sources` runs on the watching thread.
    pub fn start<T: Clone + Send + 'static>(
        name: &str,
        pace: Pace,
        sources: impl FnOnce() -> Sources + Send + 'static,
        message: T,
        tx: async_channel::Sender<T>,
    ) -> Option<Self> {
        let stop = unsafe { CreateEventW(None, true, false, None).ok()? };
        let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(stop.0) });
        let worker = stop.clone();
        std::thread::Builder::new().name(name.into()).spawn(move || run(worker, sources(), pace, message, tx)).ok()?;
        Some(Self(stop))
    }
}

type Stamp = Option<(u64, SystemTime)>;
fn stamp(file: &Path) -> Stamp {
    let meta = file.metadata().ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

pub struct Directory {
    pub handle: HANDLE,
    files: Vec<(PathBuf, Stamp)>,
}

impl Directory {
    pub fn open(path: &Path, source: &Source) -> Option<Self> {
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

    pub fn changed(&mut self) -> bool {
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

fn run<T: Clone>(stop: Arc<OwnedHandle>, mut missing: Sources, pace: Pace, message: T, tx: async_channel::Sender<T>) {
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
            if tx.try_send(message.clone()).is_err_and(|e| e.is_closed()) {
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
            deadline = Some((now + pace.quiet).min(*first.get_or_insert(now) + pace.max_wait));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn dropping_watch_interrupts_the_blocking_wait() {
        let stop = unsafe { CreateEventW(None, true, false, None).unwrap() };
        let watch = Watch(Arc::new(unsafe { OwnedHandle::from_raw_handle(stop.0) }));
        let worker = watch.0.clone();
        let (done, rx) = mpsc::channel();
        let (tx, _events) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let pace = Pace { quiet: Duration::ZERO, max_wait: Duration::ZERO };
            run(worker, Sources::new(), pace, (), tx);
            done.send(()).unwrap();
        });
        drop(watch);
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
    }
}
