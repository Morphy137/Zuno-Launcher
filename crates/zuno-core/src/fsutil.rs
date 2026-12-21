//! Small file helpers shared by the config and catalog stores.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// A hidden temp name next to `dest`, unique per process and call, so concurrent writers never
/// share a temp file and a sibling such as `x.tmp` is never clobbered.
fn temp_sibling(dest: &Path) -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    dest.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

/// Writes to a sibling temp file, flushes it to disk, then renames it over `dest`, so a crash
/// never leaves a truncated file behind (`fs::rename` replaces the target on Windows).
pub(crate) fn write_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = temp_sibling(dest);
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

/// Cross-process lock on one file, held until dropped: Zuno processes sharing a file (an isolated
/// dev instance, an older build) take it around read-modify-write. A Windows named mutex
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_never_touches_a_sibling_tmp_file() {
        let tmp = TempDir::new("atomic");
        let dest = tmp.0.join("x.json");
        let sibling = tmp.0.join("x.tmp");
        fs::write(&sibling, b"keep me").unwrap();
        write_atomic(&dest, b"{}").unwrap();
        write_atomic(&dest, b"{ }").unwrap();
        assert_eq!(fs::read(&sibling).unwrap(), b"keep me");
        assert_eq!(fs::read(&dest).unwrap(), b"{ }");
        let leftovers = fs::read_dir(&tmp.0).unwrap().count();
        assert_eq!(leftovers, 2, "no temp file is left behind");
    }

    #[test]
    fn temp_names_are_unique_per_call() {
        let dest = Path::new("a").join("config.json");
        assert_ne!(temp_sibling(&dest), temp_sibling(&dest));
    }
}
