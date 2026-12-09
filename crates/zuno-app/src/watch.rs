//! Live reaction to files written outside the UI thread (config, user themes, catalog cache): one
//! thread per folder blocks in `ReadDirectoryChangesW`, so nothing runs while nothing changes.
//! Bursts (an atomic write is a create, a write and a rename) are coalesced by the receiver.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_READ},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
            FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            ReadDirectoryChangesW,
        },
    },
    core::HSTRING,
};

/// Sends `()` on `tx` after every change under `dir` (subfolders included) until the receiver
/// is gone.
pub fn directory(dir: PathBuf, tx: async_channel::Sender<()>) {
    let spawned = std::thread::Builder::new().name("zuno-watch".into()).spawn(move || {
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(dir.as_os_str()),
                FILE_LIST_DIRECTORY.0 | GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        };
        let Ok(handle) = handle else {
            eprintln!("cannot watch {}", dir.display());
            return;
        };
        // u32 backing store keeps the buffer aligned for FILE_NOTIFY_INFORMATION.
        let mut buffer = vec![0u32; 1024];
        loop {
            let mut returned = 0u32;
            let result = unsafe {
                ReadDirectoryChangesW(
                    handle,
                    buffer.as_mut_ptr().cast(),
                    (buffer.len() * 4) as u32,
                    true,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    Some(&mut returned),
                    None,
                    None,
                )
            };
            if result.is_err() || tx.send_blocking(()).is_err() {
                break;
            }
        }
        unsafe {
            let _ = CloseHandle(handle);
        }
    });
    if let Err(e) = spawned {
        eprintln!("watcher not started: {e}");
    }
}
