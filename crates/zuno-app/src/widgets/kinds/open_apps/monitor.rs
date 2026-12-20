//! The live side of the widget, shared by every place that shows it: the sampling thread (running
//! only while a place is visible), the last sample, the order held under the pointer and End task.

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    time::Duration,
};

use zuno_core::{
    open_apps::{Options, Selection, Snapshot, Usage, end, icons::SharedIconCache, sampler, select},
    platform,
    widgets::WidgetKind,
};
use zuno_shell::gpui::{App, AppContext as _, Context, Entity, Global, Task};

use crate::state::Store;

/// How long "could not end it" stays on a row.
const FAILURE: Duration = Duration::from_secs(4);
/// Keeps a warm sampler alive briefly after the last surface hides, avoiding a cold start on
/// quick dock re-reveals while still dropping to zero background threads and 0% idle CPU.
const TEARDOWN_GRACE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug)]
pub enum Place {
    /// The hub's panel or rail; its window handle, to notice it being minimized.
    Hub(isize),
    Dock,
    /// The desktop widget's card, physical screen px, to notice it being covered.
    Desktop((i32, i32, i32, i32)),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Hub,
    Dock,
    Desktop,
}

/// What the sampling thread reads to decide whether anyone can see the widget.
#[derive(Default)]
struct Visible {
    hub: AtomicIsize,
    dock: AtomicBool,
    desktop: Mutex<Option<(i32, i32, i32, i32)>>,
}

impl Visible {
    fn seen(&self) -> bool {
        let hub = self.hub.load(Ordering::Relaxed);
        self.dock.load(Ordering::Relaxed)
            || (hub != 0 && !platform::is_minimized(hub))
            || self.desktop.lock().ok().and_then(|c| *c).is_some_and(|card| !sampler::covered(card))
    }

    fn any(&self) -> bool {
        self.dock.load(Ordering::Relaxed)
            || self.hub.load(Ordering::Relaxed) != 0
            || self.desktop.lock().is_ok_and(|c| c.is_some())
    }
}

struct Running {
    handle: sampler::Handle,
    /// What the thread was started with; another value restarts it.
    key: u64,
    _receive: Task<()>,
}

struct Shared(Entity<Monitor>);

impl Global for Shared {}

#[derive(Default)]
pub struct Monitor {
    visible: Arc<Visible>,
    running: Option<Running>,
    teardown: Option<Task<()>>,
    snapshot: Option<Rc<Snapshot>>,
    icon_cache: SharedIconCache,
    /// The row asking "end it?".
    confirm: Option<String>,
    ending: HashSet<String>,
    failed: Option<String>,
    failed_task: Option<Task<()>>,
    /// Row order kept while the pointer is over a list, so rows never move under a click.
    held: Option<Vec<String>>,
}

impl Monitor {
    /// The shared monitor; creating it starts nothing.
    pub fn get(cx: &mut App) -> Entity<Monitor> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let monitor = cx.new(|cx| {
            // A new interval, GPU choice, deactivation or catalog change reconciles the sampler.
            cx.observe_global::<Store>(|monitor: &mut Monitor, cx| {
                monitor.reconcile(cx);
            })
            .detach();
            Monitor::default()
        });
        cx.set_global(Shared(monitor.clone()));
        monitor
    }

    pub fn read(cx: &App) -> Option<&Monitor> {
        cx.try_global::<Shared>().map(|shared| shared.0.read(cx))
    }

    pub fn snapshot(cx: &App) -> Option<Rc<Snapshot>> {
        Self::read(cx).and_then(|m| m.snapshot.clone())
    }

    pub fn confirming(&self, key: &str) -> bool {
        self.confirm.as_deref() == Some(key)
    }

    pub fn ending(&self, key: &str) -> bool {
        self.ending.contains(key)
    }

    pub fn failed(&self, key: &str) -> bool {
        self.failed.as_deref() == Some(key)
    }

    /// [`select`], keeping the order held under the pointer.
    pub fn selection<'a>(&self, snapshot: &'a Snapshot, options: &Options) -> Selection<'a> {
        let mut selection = select(snapshot, options, options.sort);
        if let Some(held) = &self.held {
            let place = |u: &&Usage| held.iter().position(|k| k == &u.key).unwrap_or(usize::MAX);
            // Held rows keep their places even if they dropped out of the heaviest few.
            let mut apps: Vec<&Usage> = snapshot.apps.iter().filter(|u| held.contains(&u.key)).collect();
            apps.extend(selection.apps.iter().filter(|u| !held.contains(&u.key)));
            apps.sort_by_key(place);
            apps.truncate(selection.apps.len().max(1));
            selection.apps = apps;
            let mut background: Vec<&Usage> = snapshot.background.iter().filter(|u| held.contains(&u.key)).collect();
            background.extend(selection.background.iter().filter(|u| !held.contains(&u.key)));
            background.sort_by_key(place);
            background.truncate(selection.background.len());
            selection.background = background;
        }
        selection
    }

    pub fn top_usage<'a>(&self, snapshot: &'a Snapshot, options: &Options, limit: usize) -> Vec<&'a Usage> {
        let mut rows = zuno_core::open_apps::top_usage(snapshot, options, limit);
        if let Some(held) = &self.held {
            let mut kept: Vec<_> =
                snapshot.apps.iter().chain(&snapshot.background).filter(|u| held.contains(&u.key)).collect();
            kept.extend(rows.iter().copied().filter(|u| !held.contains(&u.key)));
            kept.sort_by_key(|u| held.iter().position(|k| k == &u.key).unwrap_or(usize::MAX));
            kept.truncate(limit);
            rows = kept;
        }
        rows
    }

    /// The pointer entered or left a list of rows.
    pub fn hold(&mut self, on: bool, cx: &mut Context<Self>) {
        self.held = match (&self.snapshot, on) {
            (Some(snapshot), true) => {
                let options = Store::of(cx).config.open_apps();
                Some(zuno_core::open_apps::top_usage(snapshot, &options, 7).iter().map(|u| u.key.clone()).collect())
            }
            _ => None,
        };
        cx.notify();
    }

    /// A place showing the widget appeared (`Some`) or went away.
    pub fn set(&mut self, slot: Slot, place: Option<Place>, cx: &mut Context<Self>) {
        match slot {
            Slot::Hub => {
                let hwnd = if let Some(Place::Hub(hwnd)) = place { hwnd } else { 0 };
                self.visible.hub.store(hwnd, Ordering::Relaxed);
            }
            Slot::Dock => self.visible.dock.store(place.is_some(), Ordering::Relaxed),
            Slot::Desktop => {
                if let Ok(mut card) = self.visible.desktop.lock() {
                    *card = if let Some(Place::Desktop(rect)) = place { Some(rect) } else { None };
                }
            }
        }
        let spawned = self.reconcile(cx);
        // Only wake an already-running sampler (e.g. one parked during idle or teardown grace);
        // a freshly spawned sampler runs Step::Prime immediately and must wait out WARM_UP.
        if place.is_some()
            && !spawned
            && let Some(running) = &self.running
        {
            running.handle.refresh();
        }
    }

    fn stop_sampler(&mut self) {
        if self.running.take().is_some() {
            self.confirm = None;
            self.held = None;
        }
    }

    /// Starts, restarts (settings or installed apps changed), or schedules teardown of the
    /// sampling thread. Returns `true` when a fresh sampler thread was spawned.
    pub fn reconcile(&mut self, cx: &mut Context<Self>) -> bool {
        let store = Store::of(cx);
        if !store.config.widget_active(WidgetKind::OpenApps) {
            self.teardown = None;
            self.stop_sampler();
            let had_snapshot = self.snapshot.take().is_some();
            self.icon_cache.clear();
            self.icon_cache = SharedIconCache::new();
            if had_snapshot {
                cx.notify();
            }
            return false;
        }
        if !self.visible.any() {
            if self.running.is_some() && self.teardown.is_none() {
                self.teardown = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(TEARDOWN_GRACE).await;
                    let _ = this.update(cx, |monitor, _| {
                        monitor.teardown = None;
                        if !monitor.visible.any() {
                            monitor.stop_sampler();
                        }
                    });
                }));
            }
            return false;
        }
        self.teardown = None;
        let options = store.config.open_apps();
        let mut hasher = DefaultHasher::new();
        (options.interval_seconds(), options.gpu, options.history_len()).hash(&mut hasher);
        for app in store.apps.iter() {
            (&app.id, &app.icon).hash(&mut hasher);
        }
        let key = hasher.finish();
        if self.running.as_ref().is_some_and(|r| r.key == key) {
            return false;
        }
        let apps = store.apps.to_vec();
        let (send, receive) = async_channel::unbounded();
        let visible = self.visible.clone();
        let icon_cache = self.icon_cache.clone();
        let emit_prime = self.snapshot.is_none();
        let handle = sampler::spawn(
            apps,
            &options,
            icon_cache,
            emit_prime,
            move || visible.seen(),
            move |snapshot| send.try_send(snapshot).is_ok(),
        );
        let _receive = cx.spawn(async move |this, cx| {
            while let Ok(snapshot) = receive.recv().await {
                let updated = this.update(cx, |monitor, cx| {
                    monitor.snapshot = Some(Rc::new(snapshot));
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        });
        self.running = Some(Running { handle, key, _receive });
        true
    }

    /// The End task button: asks first, unless the settings say not to.
    pub fn request_end(&mut self, key: &str, cx: &mut Context<Self>) {
        if Store::of(cx).config.open_apps().ask_before_ending {
            self.confirm = Some(key.to_string());
            cx.notify();
        } else {
            self.end(key, cx);
        }
    }

    pub fn cancel_end(&mut self, cx: &mut Context<Self>) {
        self.confirm = None;
        cx.notify();
    }

    pub fn end(&mut self, key: &str, cx: &mut Context<Self>) {
        self.confirm = None;
        let Some(usage) =
            self.snapshot.as_ref().and_then(|s| s.apps.iter().chain(&s.background).find(|u| u.key == key))
        else {
            cx.notify();
            return;
        };
        if usage.protected || !self.ending.insert(key.to_string()) {
            return;
        }
        let (processes, politely) = (usage.processes.clone(), Store::of(cx).config.open_apps().close_politely);
        let (send, done) = async_channel::bounded(1);
        // Waits for the app to close, so it gets a thread of its own.
        std::thread::spawn(move || {
            let _ = send.send_blocking(end::end(&processes, politely));
        });
        let key = key.to_string();
        cx.spawn(async move |this, cx| {
            let ended = done.recv().await.unwrap_or(false);
            let _ = this.update(cx, |monitor, cx| {
                monitor.ending.remove(&key);
                if !ended {
                    monitor.failed = Some(key.clone());
                    monitor.failed_task = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(FAILURE).await;
                        let _ = this.update(cx, |monitor, cx| {
                            monitor.failed = None;
                            cx.notify();
                        });
                    }));
                }
                if let Some(running) = &monitor.running {
                    running.handle.refresh();
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
