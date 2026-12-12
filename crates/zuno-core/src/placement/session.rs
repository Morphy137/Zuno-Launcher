//! Applying a set (S1): launch every item concurrently (serialising only items that would claim
//! each other's windows), find each item's real top-level window, move it to its saved layout
//! and watch it briefly. Event-driven: WinEvent hooks exist only while [`apply`] runs, on the
//! calling thread, which pumps messages and sleeps until the next event or deadline.
//!
//! Attribution of a window to an item, in order: launched process tree → console host (scripts)
//! → new window with the item's identity → after a grace period, an existing window of the item
//! brought to the front (single-instance apps reuse their window).
//!
//! Browsers and editors that restore a session (Chrome, Edge, VS Code) open more than one window
//! per launch: new windows of such an item that appear shortly after its first one are placed at
//! the same position too (best effort, not watched).

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde::Serialize;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED,
            EVENT_SYSTEM_FOREGROUND, GA_ROOT, GetAncestor, GetForegroundWindow, MSG, MWMO_INPUTAVAILABLE,
            MsgWaitForMultipleObjectsEx, OBJID_WINDOW, PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostThreadMessageW,
            QS_ALLINPUT, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP,
        },
    },
};

use super::{
    launcher::{self, Launched},
    layout::{self, Display, Resolved},
    native::{self, ProcessTree},
};
use crate::{
    config::{Item, Target, WindowLayout},
    window::{
        desktop::{self, hwnd},
        identity::{AppIdentity, WindowIdentity},
    },
};

/// A single-instance app may bring its old window forward and then open a new one: wait this
/// long before accepting the old one.
const GRACE: Duration = Duration::from_millis(1000);
const TIMEOUT: Duration = Duration::from_secs(15);
/// The shell call itself (UAC prompt, slow extension) gives up after this long, so items that
/// wait on the same identity are never blocked forever.
const LAUNCH_TIMEOUT: Duration = TIMEOUT;
/// Apps that restore their own bounds after showing get corrected during this watch.
const WATCH: Duration = Duration::from_millis(2500);
const MAX_REAPPLY: u8 = 2;
/// Safety-net enumerations for windows that became app windows without an event.
const SWEEPS: [Duration; 3] = [GRACE, Duration::from_secs(5), Duration::from_secs(10)];
const WM_WAKE: u32 = WM_APP + 1;
/// A script's console may become attachable after the last window event: re-probe this often
/// while a script is still looking for its window.
const CONSOLE_RETRY: Duration = Duration::from_millis(250);
const MAX_RECHECK: usize = 256;
/// Extra session windows of a multi-window app are placed for this long after its first window.
const EXTRAS: Duration = Duration::from_secs(8);
/// Executables (file names) that restore several windows per launch.
const MULTI_WINDOW_APPS: [&str; 4] = ["chrome.exe", "msedge.exe", "code.exe", "code - insiders.exe"];

/// One item to bring up.
#[derive(Clone, Debug)]
pub struct Request {
    pub key: String,
    pub item: Item,
    /// Apps: their identity; folders: Explorer's; scripts: none (found via their console).
    pub identity: Option<AppIdentity>,
    pub layout: Option<WindowLayout>,
    /// An open window of this item to place instead of launching it again.
    pub window: Option<isize>,
    /// False to only re-arrange open windows.
    pub launch: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Waiting,
    Launching,
    Placing,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// At its saved position.
    Placed,
    /// Moved, but the app kept another size (minimum size) or position.
    Clamped,
    /// Opened without a saved position.
    Launched,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    /// The shell refused to start it (missing file, uninstalled app).
    LaunchFailed,
    /// No window showed up in time.
    NoWindow,
    /// Windows refused the move (an elevated window).
    Denied,
    /// The window closed during placement.
    Closed,
    /// Re-arrange only: the item has no open window.
    NotOpen,
}

/// How the window was attributed to the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Found {
    /// An open window passed in by the caller.
    Open,
    ProcessTree,
    ConsoleHost,
    NewWindow,
    /// An existing window brought to the front (single-instance reuse).
    Foreground,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub key: String,
    pub outcome: Outcome,
    pub failure: Option<Failure>,
    /// Technical detail for logs (launch errors).
    #[serde(skip)]
    pub detail: Option<String>,
    #[serde(skip)]
    pub window: Option<isize>,
    pub found: Option<Found>,
    /// The saved monitor is gone: placed on the primary one.
    pub fallback: bool,
    /// Milliseconds from the start of the apply.
    pub launched_ms: Option<u64>,
    pub found_ms: Option<u64>,
    pub placed_ms: Option<u64>,
    pub done_ms: u64,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub key: String,
    pub stage: Stage,
    pub report: Option<Report>,
}

thread_local! {
    /// Hook callbacks only queue; the session loop handles events outside any Win32 callback.
    static QUEUE: RefCell<Vec<(u32, isize)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || window.is_invalid() {
        return;
    }
    crate::ffi::guard(
        "set launch event",
        || (),
        || {
            QUEUE.with(|q| {
                if let Ok(mut q) = q.try_borrow_mut() {
                    q.push((event, window.0 as isize));
                }
            })
        },
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Blocked,
    Launching,
    Detecting,
    Watching { until: Instant },
    Done,
}

struct Entry {
    req: Request,
    state: State,
    target: Option<Resolved>,
    started: Instant,
    before: HashSet<isize>,
    launched: Launched,
    grace_done: bool,
    fg_existing: Option<isize>,
    window: Option<isize>,
    /// Frame after our last move: location events that report it are our own.
    settled: Option<layout::Frame>,
    reapplied: u8,
    report: Report,
}

impl Entry {
    fn active(&self) -> bool {
        matches!(self.state, State::Launching | State::Detecting)
    }
}

struct Session<'a> {
    entries: Vec<Entry>,
    displays: Vec<Display>,
    start: Instant,
    thread: u32,
    tx: mpsc::Sender<(usize, Result<Launched, String>)>,
    rx: mpsc::Receiver<(usize, Result<Launched, String>)>,
    identities: HashMap<isize, WindowIdentity>,
    claimed: HashSet<isize>,
    /// App windows reported by events since the start, with whether it was a foreground event.
    seen: Vec<(isize, bool)>,
    /// New windows that were not app windows yet (shown cloaked, styled later).
    recheck: Vec<isize>,
    location_hooks: HashMap<u32, (isize, usize)>,
    sweeps: Vec<Instant>,
    console_retry: Option<Instant>,
    /// Entries of multi-window apps still taking extra session windows, until when.
    extras: Vec<(usize, Instant)>,
    progress: &'a mut dyn FnMut(Progress),
}

/// Brings up every request and reports each one. Blocks until all are done (≤ ~18 s); call it
/// from a dedicated thread. The hooks it installs are removed before it returns.
pub fn apply(requests: Vec<Request>, mut progress: impl FnMut(Progress)) -> Vec<Report> {
    let displays = native::displays();
    let start = Instant::now();
    let (tx, rx) = mpsc::channel();
    let entries = requests
        .into_iter()
        .map(|req| {
            let target = req.layout.as_ref().and_then(|l| layout::resolve(l, &displays));
            let report = Report {
                key: req.key.clone(),
                outcome: Outcome::Failed,
                failure: None,
                detail: None,
                window: None,
                found: None,
                fallback: target.is_some_and(|t| t.fallback),
                launched_ms: None,
                found_ms: None,
                placed_ms: None,
                done_ms: 0,
            };
            Entry {
                req,
                state: State::Blocked,
                target,
                started: start,
                before: HashSet::new(),
                launched: Launched::default(),
                grace_done: false,
                fg_existing: None,
                window: None,
                settled: None,
                reapplied: 0,
                report,
            }
        })
        .collect();
    let mut session = Session {
        entries,
        displays,
        start,
        thread: unsafe { GetCurrentThreadId() },
        tx,
        rx,
        identities: HashMap::new(),
        claimed: HashSet::new(),
        seen: Vec::new(),
        recheck: Vec::new(),
        location_hooks: HashMap::new(),
        sweeps: SWEEPS.iter().map(|d| start + *d).collect(),
        console_retry: None,
        extras: Vec::new(),
        progress: &mut progress,
    };
    for i in 0..session.entries.len() {
        session.emit(i, Stage::Waiting);
    }
    let mut msg = MSG::default();
    // Creates this thread's message queue before any launch thread posts to it.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
    }
    let detects = session.entries.iter().any(|e| e.req.launch && e.req.window.is_none());
    let hooks: Vec<HWINEVENTHOOK> = if detects {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // UWP frames are shown cloaked: OBJECT_SHOW alone misses them.
        [EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND]
            .into_iter()
            .map(|e| unsafe { SetWinEventHook(e, e, None, Some(on_event), 0, 0, flags) })
            .collect()
    } else {
        Vec::new()
    };
    session.run();
    for hook in hooks {
        unsafe {
            let _ = UnhookWinEvent(hook);
        }
    }
    for (hook, _) in std::mem::take(&mut session.location_hooks).into_values() {
        unsafe {
            let _ = UnhookWinEvent(HWINEVENTHOOK(hook as *mut _));
        }
    }
    QUEUE.with(|q| q.borrow_mut().clear());
    session.entries.into_iter().map(|e| e.report).collect()
}

/// Runs a launch so a panic becomes a failure instead of a result that never arrives.
fn guarded(launch: impl FnOnce() -> Result<Launched, String>) -> Result<Launched, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(launch))
        .unwrap_or_else(|_| Err("launch thread panicked".into()))
}

fn is_multi_window(identity: &Option<AppIdentity>) -> bool {
    identity.as_ref().is_some_and(|id| {
        id.exes.iter().any(|exe| {
            let name = std::path::Path::new(exe).file_name().map(|n| n.to_string_lossy().to_lowercase());
            name.is_some_and(|n| MULTI_WINDOW_APPS.contains(&n.as_str()))
        })
    })
}

impl Session<'_> {
    fn ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn emit(&mut self, i: usize, stage: Stage) {
        let e = &self.entries[i];
        let report = (stage == Stage::Done).then(|| e.report.clone());
        (self.progress)(Progress { key: e.req.key.clone(), stage, report });
    }

    fn run(&mut self) {
        loop {
            self.start_ready();
            let now = Instant::now();
            self.extras.retain(|&(_, until)| until > now);
            if self.entries.iter().all(|e| e.state == State::Done) && self.extras.is_empty() {
                return;
            }
            let wait = self.next_deadline().map_or(u32::MAX, |d| {
                d.saturating_duration_since(Instant::now()).as_millis().min(u128::from(u32::MAX - 1)) as u32
            });
            unsafe {
                MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            while let Ok((i, result)) = self.rx.try_recv() {
                self.on_launched(i, result);
            }
            for (event, window) in QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut())) {
                self.on_event(event, window);
            }
            self.on_tick();
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let entries = self.entries.iter().flat_map(|e| match e.state {
            State::Detecting if !e.grace_done => vec![e.started + GRACE, e.started + TIMEOUT],
            State::Detecting => vec![e.started + TIMEOUT],
            State::Launching => vec![e.started + LAUNCH_TIMEOUT],
            State::Watching { until } => vec![until],
            _ => vec![],
        });
        let detecting = self.entries.iter().any(|e| e.state == State::Detecting);
        entries
            .chain(self.sweeps.iter().copied().filter(|_| detecting))
            .chain(self.console_retry)
            .chain(self.extras.iter().map(|&(_, until)| until))
            .min()
    }

    /// Starts every blocked entry whose launch cannot be confused with a running one.
    fn start_ready(&mut self) {
        for i in 0..self.entries.len() {
            if self.entries[i].state != State::Blocked {
                continue;
            }
            let open = self.entries[i].req.window.filter(|&w| desktop::is_window(w) && !self.claimed.contains(&w));
            if let Some(window) = open {
                self.entries[i].started = Instant::now();
                self.pick(i, window, Found::Open);
                continue;
            }
            if !self.entries[i].req.launch {
                self.finish(i, Outcome::Failed, Some(Failure::NotOpen));
                continue;
            }
            let busy = self.entries.iter().any(|other| {
                other.active()
                    && matches!((&other.req.identity, &self.entries[i].req.identity), (Some(a), Some(b)) if a.overlaps(b))
            });
            if !busy {
                self.launch(i);
            }
        }
    }

    fn launch(&mut self, i: usize) {
        let e = &mut self.entries[i];
        e.before = desktop::app_windows().into_iter().collect();
        e.started = Instant::now();
        e.state = State::Launching;
        let (item, tx, thread) = (e.req.item.clone(), self.tx.clone(), self.thread);
        std::thread::spawn(move || {
            let result = guarded(|| launcher::start(&item));
            let _ = tx.send((i, result));
            unsafe {
                let _ = PostThreadMessageW(thread, WM_WAKE, WPARAM(0), LPARAM(0));
            }
        });
        self.emit(i, Stage::Launching);
    }

    fn on_launched(&mut self, i: usize, result: Result<Launched, String>) {
        // A launch that already timed out reports late: its entry is done.
        if self.entries[i].state != State::Launching {
            return;
        }
        let ms = self.ms();
        let e = &mut self.entries[i];
        e.report.launched_ms = Some(ms);
        let launched = match result {
            Ok(launched) => launched,
            Err(detail) => {
                e.report.detail = Some(detail);
                return self.finish(i, Outcome::Failed, Some(Failure::LaunchFailed));
            }
        };
        if !matches!(e.req.item.target, Target::Script { .. }) {
            let identity = e.req.identity.get_or_insert_with(AppIdentity::default);
            if let Some(image) = &launched.image {
                identity.add_exe(image);
            }
            if let Some(aumid) = &launched.aumid {
                identity.add_aumid(aumid);
            }
        }
        e.launched = launched;
        e.state = State::Detecting;
        // Windows that showed up while the launch call was still running.
        for (window, foreground) in self.seen.clone() {
            if self.entries[i].state == State::Detecting {
                self.attribute(window, foreground);
            }
        }
    }

    fn on_event(&mut self, event: u32, window: isize) {
        if event == EVENT_OBJECT_LOCATIONCHANGE {
            if let Some(i) =
                self.entries.iter().position(|e| e.window == Some(window) && matches!(e.state, State::Watching { .. }))
            {
                self.verify(i);
            }
            return;
        }
        if unsafe { GetAncestor(hwnd(window), GA_ROOT) } != hwnd(window) {
            return;
        }
        if desktop::is_app(window) {
            self.saw(window, event == EVENT_SYSTEM_FOREGROUND);
        } else if !self.recheck.contains(&window) && self.recheck.len() < MAX_RECHECK {
            self.recheck.push(window);
        }
        let ready: Vec<isize> = self.recheck.iter().copied().filter(|&w| desktop::is_app(w)).collect();
        self.recheck.retain(|w| !ready.contains(w));
        for window in ready {
            self.saw(window, false);
        }
    }

    fn saw(&mut self, window: isize, foreground: bool) {
        if !self.seen.contains(&(window, foreground)) {
            self.seen.push((window, foreground));
        }
        self.attribute(window, foreground);
    }

    fn identity(&mut self, window: isize) -> WindowIdentity {
        self.identities.entry(window).or_insert_with(|| desktop::identify(window)).clone()
    }

    /// Gives `window` to the first detecting entry it belongs to, by the rules in order.
    fn attribute(&mut self, window: isize, foreground: bool) {
        self.claim_consoles();
        if self.claimed.contains(&window) {
            return;
        }
        let detecting: Vec<usize> =
            (0..self.entries.len()).filter(|&i| self.entries[i].state == State::Detecting).collect();
        if detecting.is_empty() {
            return self.place_extra(window);
        }
        let is_new = |e: &Entry| !e.before.contains(&window);
        let pid = native::window_pid(window);
        if detecting.iter().any(|&i| self.entries[i].launched.pid.is_some() && is_new(&self.entries[i])) {
            let tree = ProcessTree::snapshot();
            let hit = detecting.iter().copied().find(|&i| {
                let e = &self.entries[i];
                is_new(e) && e.launched.pid.is_some_and(|root| tree.descendants(root).contains(&pid))
            });
            if let Some(i) = hit {
                return self.pick(i, window, Found::ProcessTree);
            }
        }
        let identity = self.identity(window);
        let matches = |e: &Entry| e.req.identity.as_ref().is_some_and(|id| id.matches(&identity));
        if let Some(i) = detecting.iter().copied().find(|&i| is_new(&self.entries[i]) && matches(&self.entries[i])) {
            return self.pick(i, window, Found::NewWindow);
        }
        if foreground
            && let Some(i) = detecting.iter().copied().find(|&i| !is_new(&self.entries[i]) && matches(&self.entries[i]))
        {
            if self.entries[i].grace_done {
                return self.pick(i, window, Found::Foreground);
            }
            self.entries[i].fg_existing.get_or_insert(window);
            return;
        }
        self.place_extra(window);
    }

    /// A further new window of a multi-window app that already got its first one: same place.
    fn place_extra(&mut self, window: isize) {
        if self.extras.is_empty() || self.claimed.contains(&window) {
            return;
        }
        let identity = self.identity(window);
        let now = Instant::now();
        let hit = self.extras.iter().find(|&&(i, until)| {
            let e = &self.entries[i];
            until > now
                && !e.before.contains(&window)
                && e.window != Some(window)
                && e.req.identity.as_ref().is_some_and(|id| id.matches(&identity))
        });
        let Some(target) = hit.and_then(|&(i, _)| self.entries[i].target) else { return };
        self.claimed.insert(window);
        if let Err(e) = native::place(window, target.frame, target.maximized) {
            eprintln!("extra window not placed: {e}");
        }
    }

    /// A script's console host is exact, so it wins: it even takes back a window that a
    /// multi-window host process (Windows Terminal) gave another item by process tree.
    fn claim_consoles(&mut self) {
        let mut released = false;
        for i in 0..self.entries.len() {
            let e = &self.entries[i];
            let (State::Detecting, Target::Script { .. }, Some(pid)) = (e.state, &e.req.item.target, e.launched.pid)
            else {
                continue;
            };
            let probed = native::console_host_window(pid);
            let Some(host) = probed.filter(|&w| desktop::is_app(w)) else { continue };
            if let Some(j) = self.entries.iter().position(|e| e.window == Some(host)) {
                let other = &self.entries[j];
                let guessed =
                    matches!(other.report.found, Some(Found::ProcessTree | Found::NewWindow | Found::Foreground));
                if !guessed || matches!(other.req.item.target, Target::Script { .. }) {
                    continue;
                }
                self.release(j);
                released = true;
            } else if self.claimed.contains(&host) {
                continue;
            }
            self.pick(i, host, Found::ConsoleHost);
        }
        if released {
            // The entry that gave its window back may already have seen its own.
            for (window, foreground) in self.seen.clone() {
                self.attribute(window, foreground);
            }
        }
    }

    /// Takes a window back from an entry, which goes back to looking for its own.
    fn release(&mut self, j: usize) {
        let Some(window) = self.entries[j].window.take() else { return };
        self.claimed.remove(&window);
        if matches!(self.entries[j].state, State::Watching { .. }) {
            self.watch_location(native::window_pid(window), false);
        }
        let e = &mut self.entries[j];
        e.state = State::Detecting;
        e.settled = None;
        e.reapplied = 0;
        e.report.window = None;
        e.report.found = None;
        e.report.found_ms = None;
        e.report.placed_ms = None;
        e.report.failure = None;
        self.emit(j, Stage::Launching);
    }

    fn scripts_pending(&self) -> bool {
        self.entries.iter().any(|e| {
            e.state == State::Detecting
                && matches!(e.req.item.target, Target::Script { .. })
                && e.launched.pid.is_some()
        })
    }

    fn on_tick(&mut self) {
        let now = Instant::now();
        if self.console_retry.is_none_or(|at| now >= at) {
            if self.console_retry.is_some() {
                self.claim_consoles();
            }
            self.console_retry = self.scripts_pending().then(|| now + CONSOLE_RETRY);
        }
        if self.sweeps.first().is_some_and(|&s| now >= s) {
            self.sweeps.retain(|&s| s > now);
            if self.entries.iter().any(|e| e.state == State::Detecting) {
                for window in desktop::app_windows() {
                    if !self.seen.iter().any(|(w, _)| *w == window) {
                        self.saw(window, false);
                    }
                }
            }
        }
        for i in 0..self.entries.len() {
            match self.entries[i].state {
                State::Detecting if now >= self.entries[i].started + TIMEOUT => {
                    self.finish(i, Outcome::Failed, Some(Failure::NoWindow))
                }
                State::Detecting if !self.entries[i].grace_done && now >= self.entries[i].started + GRACE => {
                    self.entries[i].grace_done = true;
                    self.after_grace(i);
                }
                State::Launching if now >= self.entries[i].started + LAUNCH_TIMEOUT => {
                    self.entries[i].report.detail = Some("launch timed out".into());
                    self.finish(i, Outcome::Failed, Some(Failure::LaunchFailed));
                }
                State::Watching { until } if now >= until => self.end_watch(i),
                _ => {}
            }
        }
    }

    /// No new window yet: accept a reused one (the window brought forward, or the foreground
    /// window when the app was already in front), or a script's console found without an event.
    fn after_grace(&mut self, i: usize) {
        let usable = |s: &Self, w: isize| desktop::is_app(w) && !s.claimed.contains(&w);
        self.claim_consoles();
        if self.entries[i].state != State::Detecting {
            return;
        }
        if let Some(window) = self.entries[i].fg_existing.filter(|&w| usable(self, w)) {
            return self.pick(i, window, Found::Foreground);
        }
        let foreground = unsafe { GetForegroundWindow() }.0 as isize;
        if foreground != 0 && self.entries[i].before.contains(&foreground) && usable(self, foreground) {
            let identity = self.identity(foreground);
            if self.entries[i].req.identity.as_ref().is_some_and(|id| id.matches(&identity)) {
                self.pick(i, foreground, Found::Foreground);
            }
        }
    }

    fn pick(&mut self, i: usize, window: isize, found: Found) {
        let ms = self.ms();
        self.claimed.insert(window);
        let e = &mut self.entries[i];
        e.window = Some(window);
        e.report.window = Some(window);
        e.report.found = Some(found);
        e.report.found_ms = Some(ms);
        if e.target.is_none() {
            return self.finish(i, Outcome::Launched, None);
        }
        if self.entries[i].req.launch && is_multi_window(&self.entries[i].req.identity) {
            self.extras.push((i, Instant::now() + EXTRAS));
        }
        self.emit(i, Stage::Placing);
        self.watch_location(native::window_pid(window), true);
        self.entries[i].state = State::Watching { until: Instant::now() + WATCH };
        self.move_window(i);
    }

    fn move_window(&mut self, i: usize) {
        let (Some(window), Some(target)) = (self.entries[i].window, self.entries[i].target) else { return };
        match native::place(window, target.frame, target.maximized) {
            Ok(placed) => {
                let ms = self.ms();
                let e = &mut self.entries[i];
                e.settled = Some(native::frame_bounds(window));
                if placed.exact {
                    e.report.placed_ms.get_or_insert(ms);
                }
            }
            Err(e) => {
                self.entries[i].report.detail = Some(e.to_string());
                self.end_watch_hook(i);
                self.finish(i, Outcome::Failed, Some(Failure::Denied));
            }
        }
    }

    /// A location change of a watched window: correct it unless it is where we put it (or where
    /// the app insists on being, after a few tries).
    fn verify(&mut self, i: usize) {
        let (Some(window), Some(target)) = (self.entries[i].window, self.entries[i].target) else { return };
        let handle = self.displays[target.display].handle;
        if native::is_at(window, target.frame, target.maximized, handle) {
            let ms = self.ms();
            self.entries[i].report.placed_ms.get_or_insert(ms);
            return;
        }
        let e = &mut self.entries[i];
        if e.settled == Some(native::frame_bounds(window)) || e.reapplied >= MAX_REAPPLY {
            return;
        }
        e.reapplied += 1;
        self.move_window(i);
    }

    fn end_watch(&mut self, i: usize) {
        self.end_watch_hook(i);
        let (Some(window), Some(target)) = (self.entries[i].window, self.entries[i].target) else { return };
        if !desktop::is_window(window) {
            return self.finish(i, Outcome::Failed, Some(Failure::Closed));
        }
        let handle = self.displays[target.display].handle;
        if native::is_at(window, target.frame, target.maximized, handle) {
            let ms = self.ms();
            self.entries[i].report.placed_ms.get_or_insert(ms);
            self.finish(i, Outcome::Placed, None);
        } else {
            self.finish(i, Outcome::Clamped, None);
        }
    }

    fn end_watch_hook(&mut self, i: usize) {
        if let Some(window) = self.entries[i].window {
            self.watch_location(native::window_pid(window), false);
        }
    }

    /// Reference-counted `EVENT_OBJECT_LOCATIONCHANGE` hooks scoped to one process each.
    fn watch_location(&mut self, pid: u32, on: bool) {
        if pid == 0 {
            return;
        }
        if on {
            let entry = self.location_hooks.entry(pid).or_insert_with(|| {
                let hook = unsafe {
                    SetWinEventHook(
                        EVENT_OBJECT_LOCATIONCHANGE,
                        EVENT_OBJECT_LOCATIONCHANGE,
                        None,
                        Some(on_event),
                        pid,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    )
                };
                (hook.0 as isize, 0)
            });
            entry.1 += 1;
        } else if let Some(entry) = self.location_hooks.get_mut(&pid) {
            entry.1 = entry.1.saturating_sub(1);
            if entry.1 == 0 {
                let (hook, _) = self.location_hooks.remove(&pid).expect("present");
                unsafe {
                    let _ = UnhookWinEvent(HWINEVENTHOOK(hook as *mut _));
                }
            }
        }
    }

    fn finish(&mut self, i: usize, outcome: Outcome, failure: Option<Failure>) {
        let ms = self.ms();
        let e = &mut self.entries[i];
        e.state = State::Done;
        e.report.outcome = outcome;
        e.report.failure = failure;
        e.report.done_ms = ms;
        self.emit(i, Stage::Done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_and_vs_code_restore_extra_windows() {
        let id = |exe: &str| Some(AppIdentity { exes: vec![exe.into()], aumids: Vec::new() });
        assert!(is_multi_window(&id(r"c:\program files\google\chrome\application\chrome.exe")));
        assert!(is_multi_window(&id(r"C:\Users\a\AppData\Local\Programs\Microsoft VS Code\Code.exe")));
        assert!(!is_multi_window(&id(r"c:\windows\notepad.exe")));
        assert!(!is_multi_window(&None));
    }

    #[test]
    fn a_panicking_launch_reports_a_failure() {
        assert_eq!(guarded(|| panic!("boom")), Err("launch thread panicked".into()));
        assert_eq!(guarded(|| Ok(Launched::default())), Ok(Launched::default()));
    }

    #[test]
    fn a_launch_in_progress_has_a_deadline() {
        let item = Item { id: "k".into(), name: "x".into(), target: Target::Script { path: "x.ps1".into() } };
        let start = Instant::now();
        let (tx, rx) = mpsc::channel();
        let mut progress = |_: Progress| {};
        let mut session = Session {
            entries: Vec::new(),
            displays: Vec::new(),
            start,
            thread: 0,
            tx,
            rx,
            identities: HashMap::new(),
            claimed: HashSet::new(),
            seen: Vec::new(),
            recheck: Vec::new(),
            location_hooks: HashMap::new(),
            sweeps: Vec::new(),
            console_retry: None,
            extras: Vec::new(),
            progress: &mut progress,
        };
        let report = Report {
            key: "k".into(),
            outcome: Outcome::Failed,
            failure: None,
            detail: None,
            window: None,
            found: None,
            fallback: false,
            launched_ms: None,
            found_ms: None,
            placed_ms: None,
            done_ms: 0,
        };
        let req = Request { key: "k".into(), item, identity: None, layout: None, window: None, launch: true };
        session.entries.push(Entry {
            req,
            state: State::Launching,
            target: None,
            started: start,
            before: HashSet::new(),
            launched: Launched::default(),
            grace_done: false,
            fg_existing: None,
            window: None,
            settled: None,
            reapplied: 0,
            report,
        });
        assert_eq!(session.next_deadline(), Some(start + LAUNCH_TIMEOUT));
        session.entries[0].started = start - LAUNCH_TIMEOUT;
        session.on_tick();
        assert_eq!(session.entries[0].state, State::Done);
        assert_eq!(session.entries[0].report.failure, Some(Failure::LaunchFailed));
        // The late result of the timed-out launch is ignored.
        session.on_launched(0, Ok(Launched::default()));
        assert_eq!(session.entries[0].state, State::Done);
    }
}
