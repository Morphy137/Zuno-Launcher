//! Strategies to find the real top-level window of a launched app, run side by side.
//!
//! - `pid_tree`: app window owned by the launched pid or one of its descendants.
//! - `enum_diff`: app window absent from the EnumWindows snapshot taken before launch.
//! - `win_event`: SetWinEventHook (EVENT_OBJECT_SHOW / EVENT_SYSTEM_FOREGROUND) reports a window
//!   that is (now) an app window and either new or brought to front after launch.

use std::collections::HashSet;
use std::sync::mpsc;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Instant;

use serde::Serialize;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetAncestor, GetMessageW, PostThreadMessageW, TranslateMessage,
    CHILDID_SELF, EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, GA_ROOT, MSG, OBJID_WINDOW,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
};

use crate::launch::{Kind, Launched, Target};
use crate::win;

#[derive(Clone, Copy)]
pub struct Event {
    pub hwnd: isize,
    pub foreground: bool,
    pub at: Instant,
}

static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _: u32,
    _: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || hwnd.is_invalid() {
        return;
    }
    if GetAncestor(hwnd, GA_ROOT) != hwnd {
        return;
    }
    if let Ok(mut v) = EVENTS.lock() {
        v.push(Event { hwnd: hwnd.0 as isize, foreground: event == EVENT_SYSTEM_FOREGROUND, at: Instant::now() });
    }
}

/// Out-of-context hooks need a thread pumping messages; events arrive asynchronously.
pub struct Hook {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl Hook {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let join = std::thread::spawn(move || unsafe {
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            let h1 = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_event), 0, 0, flags);
            let h2 = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, flags);
            // UWP frames are shown cloaked and only uncloaked once the app content is ready.
            let h3 = SetWinEventHook(EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(on_event), 0, 0, flags);
            let _ = tx.send(GetCurrentThreadId());
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWinEvent(h1);
            let _ = UnhookWinEvent(h2);
            let _ = UnhookWinEvent(h3);
        });
        let thread_id = rx.recv().unwrap_or(0);
        Self { thread_id, join: Some(join) }
    }

    pub fn clear(&self) {
        EVENTS.lock().unwrap().clear();
    }

    pub fn drain(&self) -> Vec<Event> {
        std::mem::take(&mut *EVENTS.lock().unwrap())
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct StrategyTimes {
    pub pid_tree_ms: Option<u64>,
    pub enum_diff_ms: Option<u64>,
    pub win_event_ms: Option<u64>,
    /// Scripts only: AttachConsole(pid) + GetConsoleWindow + root owner.
    pub console_ms: Option<u64>,
    /// Hwnds each strategy found, to see whether they agree.
    pub pid_tree_hwnd: Option<isize>,
    pub enum_diff_hwnd: Option<isize>,
    pub win_event_hwnd: Option<isize>,
    pub console_hwnd: Option<isize>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PickReason {
    /// New window in the launched process tree.
    PidTree,
    /// Window hosting the launched console process (conhost or Windows Terminal).
    ConsoleHost,
    /// New window owned by a process matching the target identity (exe name / AUMID).
    NewWindowIdentity,
    /// Pre-existing window of the target brought to front (single-instance reuse).
    ForegroundExisting,
    /// Only new window that appeared; identity unknown (e.g. script in Windows Terminal).
    NewWindowOnly,
}

pub struct Detector<'a> {
    target: &'a Target,
    before: HashSet<isize>,
    start: Instant,
    launched: Launched,
    tree: HashSet<u32>,
    pub times: StrategyTimes,
    new_seen: Vec<(isize, Instant)>,
    fg_existing: Option<isize>,
    pending: Vec<Event>,
}

impl<'a> Detector<'a> {
    pub fn new(target: &'a Target, before: HashSet<isize>, start: Instant) -> Self {
        Self {
            target,
            before,
            start,
            launched: Launched::default(),
            tree: HashSet::new(),
            times: StrategyTimes::default(),
            new_seen: Vec::new(),
            fg_existing: None,
            pending: Vec::new(),
        }
    }

    pub fn set_launched(&mut self, l: Launched) {
        self.launched = l;
    }

    fn ms(&self, at: Instant) -> u64 {
        at.duration_since(self.start).as_millis() as u64
    }

    /// Window belongs to the target: expected exe, launched exe/AUMID (resolves app execution
    /// aliases such as wt.exe -> WindowsTerminal.exe), or the target AUMID.
    fn identity_matches(&self, hwnd: HWND) -> bool {
        let exe = win::exe_name(win::pid_of(hwnd));
        let exe_ok = !exe.is_empty()
            && (self.target.expected_exe().as_deref() == Some(exe.as_str())
                || self.launched.exe.as_deref().map(win::file_name_lower).as_deref() == Some(exe.as_str()));
        if exe_ok {
            return true;
        }
        let wanted = self.launched.aumid.as_deref().or((self.target.kind == Kind::Aumid).then_some(self.target.value.as_str()));
        match (wanted, win::aumid(hwnd)) {
            (Some(w), Some(a)) => w.eq_ignore_ascii_case(&a),
            _ => false,
        }
    }

    /// One polling step; returns the picked window once the combined rule is satisfied.
    pub fn poll(&mut self, events: &[Event], grace_ms: u64) -> Option<(isize, PickReason)> {
        let now = Instant::now();
        if let Some(pid) = self.launched.pid {
            self.tree = win::process_tree(pid);
            if self.target.kind == Kind::Script && self.times.console_ms.is_none() {
                if let Some(h) = win::console_host_window(pid).filter(|h| win::is_app_window(*h)) {
                    self.times.console_ms = Some(self.ms(now));
                    self.times.console_hwnd = Some(h.0 as isize);
                }
            }
        }
        let current = win::app_windows();

        for &h in &current {
            let k = h.0 as isize;
            if self.before.contains(&k) {
                continue;
            }
            if !self.new_seen.iter().any(|(x, _)| *x == k) {
                self.new_seen.push((k, now));
            }
            if self.times.enum_diff_ms.is_none() {
                self.times.enum_diff_ms = Some(self.ms(now));
                self.times.enum_diff_hwnd = Some(k);
            }
            if self.times.pid_tree_ms.is_none() && self.tree.contains(&win::pid_of(h)) {
                self.times.pid_tree_ms = Some(self.ms(now));
                self.times.pid_tree_hwnd = Some(k);
            }
        }

        let n_pending = self.pending.len();
        let mut all = std::mem::take(&mut self.pending);
        all.extend_from_slice(events);
        for (i, e) in all.iter().enumerate() {
            // Re-checked events only help picking: an event-driven implementation would react
            // to the later UNCLOAKED/FOREGROUND event instead, which is timed on its own.
            let fresh = i >= n_pending;
            let h = win::hwnd_from(e.hwnd);
            if !win::is_app_window(h) {
                if !self.before.contains(&e.hwnd) && self.pending.len() < 256 {
                    self.pending.push(*e);
                }
                continue;
            }
            let is_new = !self.before.contains(&e.hwnd);
            if fresh && self.times.win_event_ms.is_none() && (is_new || (e.foreground && self.identity_matches(h))) {
                self.times.win_event_ms = Some(self.ms(e.at));
                self.times.win_event_hwnd = Some(e.hwnd);
            }
            if !is_new && e.foreground && self.fg_existing.is_none() && self.identity_matches(h) {
                self.fg_existing = Some(e.hwnd);
            }
        }

        if let Some(h) = self.times.pid_tree_hwnd {
            return Some((h, PickReason::PidTree));
        }
        if let Some(h) = self.times.console_hwnd {
            return Some((h, PickReason::ConsoleHost));
        }
        if let Some(&(h, _)) = self
            .new_seen
            .iter()
            .find(|(h, _)| win::is_app_window(win::hwnd_from(*h)) && self.identity_matches(win::hwnd_from(*h)))
        {
            return Some((h, PickReason::NewWindowIdentity));
        }
        let elapsed = self.ms(now);
        // Give a new window a chance before accepting a reused one: a single-instance app
        // may foreground its old window and then open a new one.
        if let Some(h) = self.fg_existing.filter(|_| elapsed > grace_ms) {
            return Some((h, PickReason::ForegroundExisting));
        }
        if elapsed > grace_ms {
            let alive: Vec<_> = self
                .new_seen
                .iter()
                .filter(|(h, _)| win::is_app_window(win::hwnd_from(*h)))
                .collect();
            if alive.len() == 1 {
                return Some((alive[0].0, PickReason::NewWindowOnly));
            }
        }
        None
    }
}
