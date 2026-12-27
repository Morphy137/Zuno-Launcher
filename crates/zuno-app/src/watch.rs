//! Live reaction to files written outside the UI thread (config, user themes, catalog cache): one
//! thread per folder blocks in `ReadDirectoryChangesW`, so nothing runs while nothing changes.
//! Bursts (an atomic write is a create, a write and a rename) are coalesced by the receiver.
//!
//! The folder is created when missing (first run), and the watch is re-armed with backoff when
//! it breaks (the folder was deleted and recreated).

#[cfg(any(feature = "agents", feature = "agent-usage"))]
pub mod trees;

use std::{path::PathBuf, time::Duration};

use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_READ, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME,
            FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
        },
    },
    core::HSTRING,
};

const RETRY_MIN: Duration = Duration::from_millis(250);
const RETRY_MAX: Duration = Duration::from_secs(30);

/// Sends `()` on `tx` after every change under `dir` (subfolders included) until the receiver
/// is gone.
pub fn directory(dir: PathBuf, tx: async_channel::Sender<()>) {
    let spawned = std::thread::Builder::new().name("zuno-watch".into()).spawn(move || {
        let mut backoff = RETRY_MIN;
        while !tx.is_closed() {
            match open(&dir) {
                Some(handle) => {
                    let watched = watch(handle, &tx);
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    if watched {
                        backoff = RETRY_MIN;
                    }
                    // The folder may have been replaced: whatever it holds now is new.
                    if tx.send_blocking(()).is_err() {
                        return;
                    }
                }
                None => eprintln!("cannot watch {}, retrying in {backoff:?}", dir.display()),
            }
            std::thread::sleep(backoff);
            backoff = next_backoff(backoff);
        }
    });
    if let Err(e) = spawned {
        eprintln!("watcher not started: {e}");
    }
}

fn next_backoff(backoff: Duration) -> Duration {
    (backoff * 2).min(RETRY_MAX)
}

/// Opens `dir` for watching, creating it first when it does not exist yet.
fn open(dir: &std::path::Path) -> Option<HANDLE> {
    std::fs::create_dir_all(dir).ok()?;
    unsafe {
        CreateFileW(
            &HSTRING::from(dir.as_os_str()),
            FILE_LIST_DIRECTORY.0 | GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .ok()
}

/// Reports changes until the watch breaks (false) or the receiver is gone (true). True also
/// when at least one change was read, so a working watch resets the backoff.
fn watch(handle: HANDLE, tx: &async_channel::Sender<()>) -> bool {
    // u32 backing store keeps the buffer aligned for FILE_NOTIFY_INFORMATION.
    let mut buffer = vec![0u32; 1024];
    let mut worked = false;
    loop {
        let mut returned = 0u32;
        let result = unsafe {
            ReadDirectoryChangesW(
                handle,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 4) as u32,
                true,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                Some(&mut returned),
                None,
                None,
            )
        };
        if result.is_err() {
            return worked;
        }
        worked = true;
        if tx.send_blocking(()).is_err() {
            return true;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn backoff_doubles_up_to_a_cap() {
        assert_eq!(next_backoff(RETRY_MIN), RETRY_MIN * 2);
        assert_eq!(next_backoff(RETRY_MAX), RETRY_MAX);
    }

    #[test]
    fn watches_a_folder_that_does_not_exist_yet() {
        let dir = std::env::temp_dir().join(format!("zuno-watch-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tx, rx) = async_channel::unbounded();
        directory(dir.clone(), tx);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !dir.is_dir() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        // Writes until the watch, armed right after the folder exists, reports one.
        let mut seen = false;
        while !seen && Instant::now() < deadline {
            std::fs::write(dir.join("config.json"), "{}").unwrap();
            std::thread::sleep(Duration::from_millis(50));
            seen = rx.try_recv().is_ok();
        }
        rx.close();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(seen, "an outside edit on first run is reported");
    }
}
