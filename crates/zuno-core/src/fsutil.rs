//! Small file helpers shared by the config and catalog stores.

use std::{fs, io::Write, path::Path};

/// Writes to a sibling temp file, flushes it to disk, then renames it over `dest`, so a crash
/// never leaves a truncated file behind (`fs::rename` replaces the target on Windows).
pub(crate) fn write_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = dest.with_extension("tmp");
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Cross-process lock on one file, held until dropped: Zuno processes sharing a file (the Tauri
/// app and the GPUI build until phase 8) take it around read-modify-write. A Windows named mutex
/// named after the file's path; a lock left by a crashed process is taken over.
pub(crate) struct FileLock {
    #[cfg(windows)]
    handle: Option<windows::Win32::Foundation::HANDLE>,
}

/// Longest wait for another process to finish its write.
#[cfg(windows)]
const LOCK_TIMEOUT_MS: u32 = 2000;

impl FileLock {
    #[cfg(windows)]
    pub fn acquire(path: &Path) -> Self {
        use windows::{
            Win32::{
                Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0},
                System::Threading::{CreateMutexW, WaitForSingleObject},
            },
            core::HSTRING,
        };
        let name = HSTRING::from(format!(r"Local\Zuno.File.{:016x}", fnv1a(&path.to_string_lossy().to_lowercase())));
        let Ok(handle) = (unsafe { CreateMutexW(None, false, &name) }) else { return Self { handle: None } };
        let wait = unsafe { WaitForSingleObject(handle, LOCK_TIMEOUT_MS) };
        if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
            Self { handle: Some(handle) }
        } else {
            // Timed out: go on unlocked rather than lose the edit.
            unsafe {
                let _ = CloseHandle(handle);
            }
            Self { handle: None }
        }
    }

    #[cfg(not(windows))]
    pub fn acquire(_path: &Path) -> Self {
        Self {}
    }
}

#[cfg(windows)]
impl Drop for FileLock {
    fn drop(&mut self) {
        use windows::Win32::{Foundation::CloseHandle, System::Threading::ReleaseMutex};
        if let Some(handle) = self.handle.take() {
            unsafe {
                let _ = ReleaseMutex(handle);
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(windows)]
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Unique scratch folder removed on drop, for tests.
#[cfg(test)]
pub(crate) struct TempDir(pub std::path::PathBuf);

#[cfg(test)]
impl TempDir {
    pub fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("zuno-core-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

#[cfg(test)]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
