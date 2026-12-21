//! End task: ask the app's windows to close, give it a moment, then terminate what is left.

use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0},
        System::Threading::{
            GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::w,
};

use super::{ProcessRef, is_protected};
use crate::window::desktop;

/// Opens Task Manager. Through the shell: its manifest asks for the highest rights available,
/// which a plain process start refuses.
pub fn open_task_manager() {
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), w!("taskmgr.exe"), None, None, SW_SHOWNORMAL);
    }
}

/// How long a polite close gets before the processes are terminated.
pub const GRACE: Duration = Duration::from_secs(3);

struct Process(HANDLE);

impl Process {
    /// `None` when the process is gone, is another one behind a reused PID or is protected;
    /// `Err` when it refuses to be ended (elevated or system) or its image cannot be read.
    fn open(target: ProcessRef) -> Result<Option<Self>, ()> {
        unsafe {
            if target.pid == GetCurrentProcessId() {
                return Ok(None);
            }
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
            let Ok(handle) = OpenProcess(access, false, target.pid) else {
                // Distinguish "already gone" from "not allowed".
                return match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, target.pid) {
                    Ok(handle) => {
                        let process = Self(handle);
                        if process.created() == Some(target.created) { Err(()) } else { Ok(None) }
                    }
                    Err(e) if e.code() == windows::Win32::Foundation::E_ACCESSDENIED => Err(()),
                    Err(_) => Ok(None),
                };
            };
            let process = Self(handle);
            if process.created() != Some(target.created) {
                return Ok(None);
            }
            // An unreadable image could be anything, a protected process included: refuse.
            let image = desktop::image_of(process.0).ok_or(())?;
            Ok((!is_protected(image.rsplit('\\').next().unwrap_or_default())).then_some(process))
        }
    }

    fn created(&self) -> Option<u64> {
        let (mut created, mut exit, mut kernel, mut user) =
            (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe { GetProcessTimes(self.0, &mut created, &mut exit, &mut kernel, &mut user).ok()? };
        Some(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
    }

    fn exited(&self, wait: Duration) -> bool {
        unsafe { WaitForSingleObject(self.0, wait.as_millis() as u32) == WAIT_OBJECT_0 }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Ends `targets`; true when every one of them (that may be ended) is gone. Blocks for up to the
/// grace period, so call it off the UI thread.
pub fn end(targets: &[ProcessRef], politely: bool) -> bool {
    let mut refused = false;
    let mut open: Vec<(u32, Process)> = Vec::new();
    for &target in targets {
        match Process::open(target) {
            Ok(Some(process)) => open.push((target.pid, process)),
            Ok(None) => {}
            Err(()) => refused = true,
        }
    }
    if politely {
        let mut asked = false;
        for window in desktop::app_windows() {
            let owner = desktop::pid_of(desktop::hwnd(window));
            let hosted = desktop::app_pid(window);
            if open.iter().any(|(pid, _)| *pid == owner || Some(*pid) == hosted) {
                desktop::close(window);
                asked = true;
            }
        }
        // Programs without a window have nobody to ask.
        if asked {
            let deadline = Instant::now() + GRACE;
            open.retain(|(_, p)| !p.exited(deadline.saturating_duration_since(Instant::now())));
        }
    }
    for (_, process) in &open {
        unsafe {
            let _ = TerminateProcess(process.0, 1);
        }
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    let survivors = open.iter().any(|(_, p)| !p.exited(deadline.saturating_duration_since(Instant::now())));
    !refused && !survivors
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    fn reference(pid: u32) -> ProcessRef {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.expect("child");
        ProcessRef { pid, created: Process(handle).created().expect("creation time") }
    }

    #[test]
    fn ends_only_the_process_it_was_given() {
        // A child of this test, waiting on its own input.
        let mut child = Command::new("cmd.exe")
            .args(["/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("cmd");
        let target = reference(child.id());
        // A reused PID (another creation time) is left alone.
        assert!(end(&[ProcessRef { created: target.created + 1, ..target }], false));
        assert!(child.try_wait().unwrap().is_none());
        assert!(end(&[target], true));
        assert!(child.wait().is_ok());
        assert!(end(&[reference(std::process::id())], false), "never ends itself");
    }
}
