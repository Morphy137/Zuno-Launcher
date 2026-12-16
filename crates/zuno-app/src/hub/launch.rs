//! Sets at run time (`app/src-tauri/src/sets.rs`): launching a set with its saved layout, saving
//! the current layout and telling which sets are running. A launch runs on its own thread
//! (`placement::session` pumps its own messages there) and reports progress per item through the
//! app's input loop.

use std::collections::{BTreeMap, HashMap, HashSet};

use zuno_core::{
    catalog::{CatalogApp, lookup::Lookup},
    config::{Config, Set, WindowLayout},
    hub::RunningSetView,
    placement::{
        self,
        matching::OpenWindow,
        native,
        session::{self, Failure, Outcome, Progress, Report, Request, Stage},
    },
    widgets::WidgetKind,
    window::{desktop, tracker::Tracker},
};

use crate::app::{Input, Inputs};

/// One item's launch state, as the set overlay shows it on the tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemProgress {
    pub stage: Stage,
    pub outcome: Option<Outcome>,
    pub failure: Option<Failure>,
}

impl ItemProgress {
    pub fn is_done(&self) -> bool {
        self.stage == Stage::Done
    }
}

#[derive(Default)]
pub struct SetRuntime {
    /// Window of each item that Zuno opened (or matched when saving), per set.
    windows: HashMap<String, HashMap<String, isize>>,
    /// Sets with a launch in flight.
    busy: HashSet<String>,
    tracker: Tracker,
    /// Launch progress per set and item; kept after the launch until the set is closed.
    pub progress: HashMap<String, HashMap<String, ItemProgress>>,
}

impl SetRuntime {
    /// Windows remembered for `set_id` that are still open app windows.
    fn remembered(&mut self, set_id: &str) -> HashMap<String, isize> {
        let windows = self.windows.entry(set_id.to_string()).or_default();
        windows.retain(|_, w| desktop::is_window(*w) && desktop::is_app(*w));
        windows.clone()
    }

    fn open_windows(&mut self) -> Vec<OpenWindow> {
        self.tracker.rescan();
        self.tracker.windows()
    }

    fn open_items(&mut self, set: &Set, apps: &[CatalogApp], windows: &[OpenWindow]) -> Vec<Option<isize>> {
        let remembered = self.remembered(&set.id);
        placement::open_items(set, &Lookup::new(apps), &placement::windows_dir(), &remembered, windows)
    }

    /// Sets with at least one open window (only worth computing while their widget shows).
    pub fn running(&mut self, config: &Config, apps: &[CatalogApp]) -> Vec<RunningSetView> {
        if !(config.widget_in_panel(WidgetKind::RunningSets) || config.widget_on_desktop(WidgetKind::RunningSets)) {
            return Vec::new();
        }
        let displays = native::displays();
        let windows = self.open_windows();
        config
            .sets
            .iter()
            .filter_map(|set| {
                let open: Vec<isize> = self.open_items(set, apps, &windows).into_iter().flatten().collect();
                let monitors: HashSet<usize> = open.iter().filter_map(|&w| native::display_of(w, &displays)).collect();
                (!open.is_empty()).then(|| RunningSetView {
                    set_id: set.id.clone(),
                    name: set.name.clone(),
                    open: open.len(),
                    total: set.items.len(),
                    monitors: monitors.len().max(1),
                })
            })
            .collect()
    }

    pub fn is_busy(&self, set_id: &str) -> bool {
        self.busy.contains(set_id)
    }

    /// Launches every item of `set` and places each window at its saved position; items whose
    /// window Zuno opened earlier and that is still open are placed again instead of opened
    /// twice. Progress arrives as [`Input::SetProgress`], the end as [`Input::SetDone`].
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    pub fn launch(&mut self, set: &Set, apps: &[CatalogApp], inputs: Inputs) {
        if !self.busy.insert(set.id.clone()) {
            return;
        }
        self.progress.remove(&set.id);
        let remembered = self.remembered(&set.id);
        let probes = placement::set_probes(set, &Lookup::new(apps), &placement::windows_dir(), &remembered);
        let requests: Vec<Request> = set
            .items
            .iter()
            .zip(probes)
            .map(|(item, probe)| Request {
                key: item.id.clone(),
                item: item.clone(),
                identity: probe.identity,
                layout: set.layout.get(&item.id).cloned(),
                window: remembered.get(&item.id).copied(),
                launch: true,
            })
            .collect();
        let set_id = set.id.clone();
        let spawned = std::thread::Builder::new().name("zuno-set-launch".into()).spawn(move || {
            let reports = session::apply(requests, |progress: Progress| {
                inputs.send(Input::SetProgress(set_id.clone(), progress));
            });
            inputs.send(Input::SetDone(set_id, reports));
        });
        if let Err(e) = spawned {
            eprintln!("set launch not started: {e}");
            self.busy.remove(&set.id);
        }
    }

    pub fn on_progress(&mut self, set_id: &str, progress: Progress) {
        let report = progress.report.as_ref();
        self.progress.entry(set_id.to_string()).or_default().insert(
            progress.key.clone(),
            ItemProgress {
                stage: progress.stage,
                outcome: report.map(|r| r.outcome),
                failure: report.and_then(|r| r.failure),
            },
        );
    }

    pub fn on_done(&mut self, set_id: &str, reports: &[Report]) {
        self.windows
            .entry(set_id.to_string())
            .or_default()
            .extend(reports.iter().filter_map(|r| Some((r.key.clone(), r.window?))));
        self.busy.remove(set_id);
    }

    /// Where each item's window is now; items without an open window keep no position. Returns
    /// the layout and how many items were saved.
    pub fn capture_layout(&mut self, set: &Set, apps: &[CatalogApp]) -> (BTreeMap<String, WindowLayout>, usize) {
        let windows = self.open_windows();
        let open = self.open_items(set, apps, &windows);
        let displays = native::displays();
        let layout: BTreeMap<_, _> = set
            .items
            .iter()
            .zip(&open)
            .filter_map(|(item, w)| Some((item.id.clone(), placement::capture((*w)?, &displays)?)))
            .collect();
        // The windows just saved are the set's windows: "Launch set" re-places them while open.
        self.windows
            .entry(set.id.clone())
            .or_default()
            .extend(set.items.iter().zip(open).filter_map(|(item, w)| Some((item.id.clone(), w?))));
        let saved = layout.len();
        (layout, saved)
    }

    /// Results of a finished launch are dropped when the set closes.
    pub fn clear_finished(&mut self, set_id: &str) {
        if !self.busy.contains(set_id) {
            self.progress.remove(set_id);
        }
    }
}
