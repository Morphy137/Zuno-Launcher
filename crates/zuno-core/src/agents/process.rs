//! Whether an agent's process is still there, and which processes started it.

use std::collections::HashMap;

use windows::Win32::{
    Foundation::{CloseHandle, E_ACCESSDENIED, FILETIME, STILL_ACTIVE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
        },
        Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

/// Most ancestors kept: the agent, its shell, its terminal and what started them.
const CHAIN_MAX: usize = 12;
/// 100 ns ticks between 1601-01-01 (process times) and 1970-01-01.
const EPOCH: i64 = 116_444_736_000_000_000;

/// Unix seconds a file time stands for.
pub fn unix_of(file_time: u64) -> i64 {
    (file_time as i64 - EPOCH).div_euclid(10_000_000)
}

/// When process `pid` started (Unix seconds), `None` when it is gone. One that cannot be looked at
/// (it runs elevated) is there, with an unknown start.
fn started(pid: u32) -> Option<Option<i64>> {
    unsafe {
        let handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => handle,
            Err(e) => return (e.code() == E_ACCESSDENIED).then_some(None),
        };
        let mut code = 0;
        let running = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let (mut created, mut rest) = (FILETIME::default(), [FILETIME::default(); 3]);
        let [exited, kernel, user] = &mut rest;
        let timed = GetProcessTimes(handle, &mut created, exited, kernel, user).is_ok();
        let _ = CloseHandle(handle);
        let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        running.then_some(timed.then(|| unix_of(ticks)))
    }
}

/// Whether `pid` is the process that was there at `at` (Unix seconds): Windows gives the number of
/// a closed process to a new one.
pub fn alive(pid: u32, at: i64) -> bool {
    started(pid).is_some_and(|start| start.is_none_or(|start| start <= at + 2))
}

/// The processes running now.
pub struct Processes(HashMap<u32, (u32, String)>);

impl Processes {
    pub fn snapshot() -> Self {
        let mut list = HashMap::new();
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Self(list) };
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
            while more {
                let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
                list.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
                more = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
        }
        Self(list)
    }

    /// Whether a program of this file name runs (`codex.exe`).
    pub fn runs(&self, exe: &str) -> bool {
        self.find(exe).is_some()
    }

    /// The process of a running program, by its file name.
    pub fn find(&self, exe: &str) -> Option<u32> {
        self.0.iter().find(|(_, (_, name))| name == exe).map(|(pid, _)| *pid)
    }

    /// An Electron editor can own its window in any of its processes.
    pub fn matching(&self, exe: &str) -> Vec<u32> {
        self.0.iter().filter_map(|(&pid, (_, name))| (name == exe).then_some(pid)).collect()
    }

    /// `pid`'s ancestors, nearest first.
    pub fn ancestors(&self, mut pid: u32) -> Vec<u32> {
        let mut chain = Vec::new();
        while let Some((parent, _)) = self.0.get(&pid) {
            if *parent == 0 || chain.contains(parent) || chain.len() >= CHAIN_MAX {
                break;
            }
            chain.push(*parent);
            pid = *parent;
        }
        chain
    }

    /// The agent that ran the hook `pid` and its ancestors. The shell an agent may start a hook
    /// with goes away with the hook, so it does not count.
    pub fn agent_of(&self, pid: u32) -> Vec<u32> {
        let mut chain = self.ancestors(pid);
        let shells = chain.iter().take_while(|pid| self.0.get(pid).is_some_and(|(_, name)| is_shell(name))).count();
        if shells < chain.len() {
            chain.drain(..shells);
        }
        chain
    }
}

fn is_shell(exe: &str) -> bool {
    matches!(exe, "cmd.exe" | "powershell.exe" | "pwsh.exe" | "bash.exe" | "sh.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_is_alive_until_it_ends() {
        let now = crate::agents::unix_now();
        assert!(alive(std::process::id(), now));
        // The number now belongs to a process younger than the session.
        assert!(!alive(std::process::id(), 1_000_000));
        let mut child = std::process::Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        child.wait().unwrap();
        assert!(!alive(child.id(), now));
    }

    #[test]
    fn hook_shells_are_not_the_agent() {
        let list = [(9, 8, "zuno.exe"), (8, 7, "cmd.exe"), (7, 6, "claude.exe"), (6, 5, "pwsh.exe"), (5, 0, "wt.exe")];
        let processes = Processes(list.into_iter().map(|(pid, parent, name)| (pid, (parent, name.into()))).collect());
        assert_eq!(processes.ancestors(9), [8, 7, 6, 5]);
        assert_eq!(processes.agent_of(9), [7, 6, 5]);
        assert!(processes.runs("claude.exe") && !processes.runs("codex.exe"));
    }
}
