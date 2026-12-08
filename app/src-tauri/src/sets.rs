//! Sets at runtime (M4): launching with the saved layout, re-arranging open windows, saving the
//! current layout and telling which sets are running. Launches run on their own thread
//! (`placement::session` pumps its own messages there) and report progress per item.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use zuno_core::{
    catalog::lookup::Lookup,
    config::Set,
    placement::{
        self,
        matching::{self, ItemProbe, OpenWindow},
        native,
        session::{self, Failure, Outcome, Report, Request, Stage},
    },
    window::desktop,
};

use crate::{hub, running::Tracker, state::AppState};

pub const EVENT_PROGRESS: &str = "zuno://set-progress";

#[derive(Default)]
pub struct Runtime {
    /// Window of each item that Zuno opened (or matched when saving), per set.
    windows: HashMap<String, HashMap<String, isize>>,
    /// Sets with a launch in flight.
    busy: HashSet<String>,
    /// Hub's own window tracker (the dock keeps one on the UI thread).
    tracker: Tracker,
    /// Running sets last pushed to the hub.
    last_running: Vec<RunningSetView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningSetView {
    pub set_id: String,
    pub name: String,
    pub open: usize,
    pub total: usize,
    /// Monitors the open windows are on.
    pub monitors: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressPayload {
    set_id: String,
    /// False for a re-arrange.
    launch: bool,
    item_id: String,
    stage: Stage,
    outcome: Option<Outcome>,
    failure: Option<Failure>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    saved: usize,
    total: usize,
}

/// Windows remembered for `set_id` that are still open app windows.
fn remembered(state: &AppState, set_id: &str) -> HashMap<String, isize> {
    let mut runtime = state.runtime();
    let windows = runtime.windows.entry(set_id.to_string()).or_default();
    windows.retain(|_, w| desktop::is_window(*w) && desktop::is_app(*w));
    windows.clone()
}

fn remember(state: &AppState, set_id: &str, found: impl IntoIterator<Item = (String, isize)>) {
    state.runtime().windows.entry(set_id.to_string()).or_default().extend(found);
}

fn probes(state: &AppState, set: &Set, remembered: &HashMap<String, isize>) -> Vec<ItemProbe> {
    let inner = state.lock();
    let lookup = Lookup::new(&inner.apps);
    let windir = placement::windows_dir();
    set.items.iter().map(|item| placement::probe(item, &lookup, &windir, remembered.get(&item.id).copied())).collect()
}

/// Open app windows, freshly rescanned. Titles are read after the runtime lock is released: a
/// window call made under a lock can wait on a thread that is itself waiting for that lock.
fn open_windows(state: &AppState) -> Vec<OpenWindow> {
    let tracker = {
        let mut runtime = state.runtime();
        runtime.tracker.rescan();
        runtime.tracker.clone()
    };
    tracker.windows()
}

/// Each item's open window, if any.
pub fn open_items(state: &AppState, set: &Set, windows: &[OpenWindow]) -> Vec<Option<isize>> {
    matching::assign(&probes(state, set, &remembered(state, &set.id)), windows)
}

/// Launches a set (`launch`) or only re-arranges its open windows. Items whose window Zuno
/// opened earlier and that is still open are placed again instead of opened twice. Returns at
/// once; progress arrives as [`EVENT_PROGRESS`].
pub fn start(app: &AppHandle, set_id: &str, launch: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let set = state.lock().config.set(set_id).cloned().ok_or("unknown set")?;
    if !state.runtime().busy.insert(set.id.clone()) {
        return Ok(());
    }
    let remembered = remembered(&state, &set.id);
    let probes = probes(&state, &set, &remembered);
    let open: Vec<Option<isize>> = if launch {
        set.items.iter().map(|item| remembered.get(&item.id).copied()).collect()
    } else {
        matching::assign(&probes, &open_windows(&state))
    };
    let requests: Vec<Request> = set
        .items
        .iter()
        .zip(probes)
        .zip(open)
        .map(|((item, probe), window)| Request {
            key: item.id.clone(),
            item: item.clone(),
            identity: probe.identity,
            layout: set.layout.get(&item.id).cloned(),
            window,
            launch,
        })
        .collect();
    let app = app.clone();
    std::thread::spawn(move || {
        let set_id = set.id.clone();
        let reports = session::apply(requests, |progress| {
            let report = progress.report.as_ref();
            let payload = ProgressPayload {
                set_id: set_id.clone(),
                launch,
                item_id: progress.key,
                stage: progress.stage,
                outcome: report.map(|r| r.outcome),
                failure: report.and_then(|r| r.failure),
            };
            let _ = app.emit(EVENT_PROGRESS, payload);
        });
        let state = app.state::<AppState>();
        remember(&state, &set_id, reports.iter().filter_map(|r| Some((r.key.clone(), r.window?))));
        state.runtime().busy.remove(&set_id);
        log(&set.name, launch, &reports);
        hub::emit(&app);
    });
    Ok(())
}

fn log(name: &str, launch: bool, reports: &[Report]) {
    let verb = if launch { "launch" } else { "arrange" };
    for r in reports {
        crate::perf::log(&format!(
            "set {verb} {name}\t{}\t{:?}\t{:?}\tfound {:?} ms\tplaced {:?} ms\tdone {} ms{}",
            r.key,
            r.outcome,
            r.found,
            r.found_ms,
            r.placed_ms,
            r.done_ms,
            r.detail.as_deref().map(|d| format!("\t{d}")).unwrap_or_default(),
        ));
    }
}

/// Running sets for the hub (only computed while the Running sets widget is shown).
pub fn running(state: &AppState) -> Vec<RunningSetView> {
    let sets = {
        let inner = state.lock();
        if !crate::widgets::wants_running_sets(&inner.config) {
            return Vec::new();
        }
        inner.config.sets.clone()
    };
    let displays = native::displays();
    let windows = open_windows(state);
    let views: Vec<RunningSetView> = sets
        .iter()
        .filter_map(|set| {
            let open: Vec<isize> = open_items(state, set, &windows).into_iter().flatten().collect();
            let monitors: HashSet<usize> = open.iter().filter_map(|&w| native::display_of(w, &displays)).collect();
            (!open.is_empty()).then(|| RunningSetView {
                set_id: set.id.clone(),
                name: set.name.clone(),
                open: open.len(),
                total: set.items.len(),
                monitors: monitors.len().max(1),
            })
        })
        .collect();
    state.runtime().last_running = views.clone();
    views
}

/// Window change while the hub shows: push new state only when the running sets changed.
pub fn refresh_running(app: &AppHandle) {
    let state = app.state::<AppState>();
    let before = state.runtime().last_running.clone();
    if running(&state) != before {
        hub::emit(app);
    }
}

// ---- Commands --------------------------------------------------------------------------------

/// Launches every item of a set and places each window at its saved position.
#[tauri::command]
pub fn launch_set(app: AppHandle, set_id: String) -> Result<(), String> {
    start(&app, &set_id, true)
}

/// Moves the set's open windows back to their saved positions without launching anything.
#[tauri::command]
pub fn arrange_set(app: AppHandle, set_id: String) -> Result<(), String> {
    start(&app, &set_id, false)
}

/// Saves where each item's window is now. Items without an open window keep no position.
#[tauri::command]
pub fn save_layout(app: AppHandle, state: State<'_, AppState>, set_id: String) -> Result<SaveResult, String> {
    let set = state.lock().config.set(&set_id).cloned().ok_or("unknown set")?;
    let windows = open_windows(&state);
    let open = open_items(&state, &set, &windows);
    let displays = native::displays();
    let layout: std::collections::BTreeMap<_, _> = set
        .items
        .iter()
        .zip(&open)
        .filter_map(|(item, w)| Some((item.id.clone(), placement::capture((*w)?, &displays)?)))
        .collect();
    let saved = layout.len();
    // The windows just saved are the set's windows: "Launch set" re-places them while open.
    remember(&state, &set.id, set.items.iter().zip(open).filter_map(|(item, w)| Some((item.id.clone(), w?))));
    state.edit_config(|c| c.save_layout(&set.id, layout));
    hub::emit(&app);
    Ok(SaveResult { saved, total: set.items.len() })
}

/// Forgets one item's saved position, or every position of the set without `item_id`.
#[tauri::command]
pub fn clear_layout(app: AppHandle, state: State<'_, AppState>, set_id: String, item_id: Option<String>) {
    state.edit_config(|c| c.clear_layout(&set_id, item_id.as_deref()));
    hub::emit(&app);
}
