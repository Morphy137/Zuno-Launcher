//! The desktop widgets module: one [`WidgetWindow`] per widget the config puts on the desktop,
//! opened at start where it was left (clamped onto a visible display), kept in step with the
//! config, the media session, window changes (Running sets) and the date (Subscriptions), and the
//! live ghost a card becomes while it is dragged out of the hub.
//!
//! Nothing runs while nothing changes: data arrives as events, the date check is one timer to the
//! next local midnight (checked in short stretches), and only while a Subscriptions widget is on
//! the desktop.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use zuno_core::{
    config::Config,
    dock::{
        media::MediaInfo,
        winevents::{self, Watcher, WinEvent},
    },
    hub::{self as model, RunningSetView},
    placement::{
        layout::{Display, Frame},
        native,
    },
    widgets::{self, DesktopWidget, WidgetKind, WidgetSize, desktop},
};
use zuno_shell::{
    Surface, SurfaceKind, SurfaceOptions,
    gpui::{
        App, AppContext as _, BorrowAppContext as _, Bounds, Context, Entity, Global, Task, WindowHandle, point, px,
        size,
    },
};
use zuno_ui::Theme;

use super::{Actions, live, window::WidgetWindow};
use crate::{
    app::{HubRequest, Input, Inputs},
    hub::launch::SetRuntime,
    state::Store,
};

/// Window changes come in bursts; the Running sets widget follows once they settle.
const WINDOWS_SETTLE: Duration = Duration::from_millis(60);
/// Pause before looking which widgets the windows cover, long enough to skip most of a drag.
const COVERED_SETTLE: Duration = Duration::from_millis(400);
/// Gap kept from the screen edges and between widgets placed from the menu, logical px.
const GAP: f32 = 12.0;

struct Ghost {
    kind: WidgetKind,
    /// Card top-left, physical px.
    at: (i32, i32),
    shown: bool,
    dropped: bool,
}

struct DesktopGlobal(Entity<Desktop>);

impl Global for DesktopGlobal {}

pub struct Desktop {
    windows: HashMap<WidgetKind, WindowHandle<WidgetWindow>>,
    opening: HashSet<WidgetKind>,
    ghost: Option<Ghost>,
    media: Option<MediaInfo>,
    runtime: SetRuntime,
    running: Vec<RunningSetView>,
    windows_task: Option<Task<()>>,
    covered_task: Option<Task<()>>,
    midnight: Option<Task<()>>,
}

impl Desktop {
    /// Opens the saved widgets and makes the module reachable from the hub ([`Desktop::get`]).
    pub fn start(cx: &mut App) -> Entity<Desktop> {
        let desktop = cx.new(|_| Desktop {
            windows: HashMap::new(),
            opening: HashSet::new(),
            ghost: None,
            media: None,
            runtime: SetRuntime::default(),
            running: Vec::new(),
            windows_task: None,
            covered_task: None,
            midnight: None,
        });
        cx.set_global(DesktopGlobal(desktop.clone()));
        desktop.update(cx, |d, cx| d.sync(cx));
        desktop
    }

    pub fn get(cx: &App) -> Option<Entity<Desktop>> {
        cx.try_global::<DesktopGlobal>().map(|g| g.0.clone())
    }

    // ---- Keeping in step ------------------------------------------------------------------------

    /// Opens, closes and refreshes windows to match the config.
    pub fn sync(&mut self, cx: &mut Context<Self>) {
        let config = Store::of(cx).config.clone();
        // A placement without its widget (a hand edit) is ignored.
        let on_desktop: Vec<WidgetKind> = config
            .desktop_widgets
            .iter()
            .map(|w| w.kind)
            .filter(|k| config.widget_on_desktop(*k) && super::available(*k))
            .collect();
        for kind in WidgetKind::ALL.into_iter().filter(|k| !on_desktop.contains(k)) {
            live::set_shown(kind, live::Place::Desktop, false, cx);
        }
        let ghost = self.ghost.as_ref().map(|g| g.kind);
        let gone: Vec<WidgetKind> =
            self.windows.keys().filter(|k| !on_desktop.contains(k) && Some(**k) != ghost).copied().collect();
        for kind in gone {
            self.close(kind, cx);
        }
        let watch = on_desktop.contains(&WidgetKind::RunningSets);
        winevents::watch_windows(Watcher::Widgets, watch);
        self.running = if watch { self.runtime.running(&config, &Store::of(cx).apps) } else { Vec::new() };
        let displays = native::displays();
        for widget in config.desktop_widgets.iter().filter(|w| on_desktop.contains(&w.kind)) {
            if !self.windows.contains_key(&widget.kind) && !self.opening.contains(&widget.kind) {
                let at = place_of(widget, &displays, cx);
                self.open(widget.kind, widget.size, at, false, cx);
            }
        }
        self.push_views(cx);
        self.look_for_covered(cx);
        self.arm_midnight(on_desktop.contains(&WidgetKind::Subscriptions), cx);
    }

    fn push_views(&mut self, cx: &mut Context<Self>) {
        let today = widgets::today();
        let views: Vec<(WidgetKind, Option<model::WidgetView>)> = {
            let (store, rates) = (Store::of(cx), super::exchange::rates(cx));
            self.windows
                .keys()
                .map(|&kind| (kind, model::widget_view(&store.config, kind, &store.apps, &self.running, today, rates)))
                .collect()
        };
        for (kind, view) in views {
            let media = (kind == WidgetKind::Media).then(|| self.media.clone()).flatten();
            if let Some(handle) = self.windows.get(&kind) {
                // Size, lock and settings live in the config: every window looks again.
                let _ = handle.update(cx, |w, _, cx| {
                    w.set_view(view, cx);
                    w.set_media(media, cx);
                    cx.notify();
                });
            }
        }
    }

    /// Subscriptions count days: one wake at the next local midnight while that widget is out.
    fn arm_midnight(&mut self, on: bool, cx: &mut Context<Self>) {
        if !on {
            self.midnight = None;
            return;
        }
        if self.midnight.is_some() {
            return;
        }
        let armed = widgets::today();
        self.midnight = Some(cx.spawn(async move |this, cx| {
            // Timers stop while the PC sleeps and a day is not always 24 h: wait in short stretches
            // and look at the date after each, so a resume or a daylight saving change is caught.
            loop {
                cx.background_executor().timer(midnight_wait(seconds_into_day())).await;
                if widgets::today() != armed {
                    break;
                }
            }
            let _ = this.update(cx, |d, cx| {
                d.midnight = None;
                d.sync(cx);
            });
        }));
    }

    pub fn set_media(&mut self, info: Option<MediaInfo>, cx: &mut Context<Self>) {
        self.media = info.clone();
        if let Some(handle) = self.windows.get(&WidgetKind::Media) {
            let _ = handle.update(cx, |w, _, cx| w.set_media(info, cx));
        }
    }

    /// Finds out, once window changes settle, which cards an app covers: a widget nobody can see
    /// does not count as shown.
    fn look_for_covered(&mut self, cx: &mut Context<Self>) {
        if self.windows.is_empty() || self.covered_task.is_some() {
            return;
        }
        self.covered_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COVERED_SETTLE).await;
            let Ok(cards) = this.update(cx, |d, cx| {
                // This very task: dropping it would cancel the rest.
                if let Some(task) = d.covered_task.take() {
                    task.detach();
                }
                d.windows
                    .iter()
                    .filter_map(|(kind, handle)| Some((*kind, handle.read(cx).ok()?.card_rect(cx))))
                    .collect::<Vec<_>>()
            }) else {
                return;
            };
            let covered = cx
                .background_spawn(async move {
                    let frames = native::app_frames();
                    cards
                        .into_iter()
                        .map(|(kind, card)| (kind, frames.iter().any(|f| f.contains(&card))))
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |d, cx| {
                for (kind, covered) in covered {
                    let shown = !covered && d.windows.contains_key(&kind);
                    live::set_shown(kind, live::Place::Desktop, shown, cx);
                    if let Some(handle) = d.windows.get(&kind) {
                        let _ = handle.update(cx, |w, _, _| w.set_covered(covered));
                    }
                }
            });
        }));
    }

    /// Window changes: covered widgets pause their feeds and the Running sets widget follows
    /// (both coalesced).
    pub fn on_win_event(&mut self, event: WinEvent, cx: &mut Context<Self>) {
        self.look_for_covered(cx);
        if event != WinEvent::WindowsChanged
            || !self.windows.contains_key(&WidgetKind::RunningSets)
            || self.windows_task.is_some()
        {
            return;
        }
        self.windows_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WINDOWS_SETTLE).await;
            let _ = this.update(cx, |d, cx| {
                d.windows_task = None;
                let store = Store::of(cx);
                let running = d.runtime.running(&store.config, &store.apps);
                if running != d.running {
                    d.running = running;
                    d.push_views(cx);
                }
            });
        }));
    }

    /// The Focus timer moved: its card redraws.
    #[cfg(feature = "focus")]
    pub fn focus_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.windows.get(&WidgetKind::Focus) {
            let _ = handle.update(cx, |_, _, cx| cx.notify());
        }
    }

    /// Monitors, DPI or work areas changed: every widget goes back to its saved place, clamped
    /// onto a display that is still there.
    pub fn displays_changed(&mut self, cx: &mut Context<Self>) {
        let displays = native::displays();
        let placements = Store::of(cx).config.desktop_widgets.clone();
        for widget in placements {
            let at = place_of(&widget, &displays, cx);
            if let Some(handle) = self.windows.get(&widget.kind) {
                let _ = handle.update(cx, |w, _, cx| w.move_to(at, cx));
            }
        }
    }

    // ---- Windows --------------------------------------------------------------------------------

    fn open(&mut self, kind: WidgetKind, widget_size: WidgetSize, at: (i32, i32), ghost: bool, cx: &mut Context<Self>) {
        self.opening.insert(kind);
        let zoom = Theme::widget(cx).tokens().ui_scale;
        let (w, h) = widget_size.size_for(kind);
        // GPUI wants logical bounds; the window places itself in physical px right away.
        let bounds =
            Bounds::new(point(px(at.0 as f32), px(at.1 as f32)), size(px((w + 32.0) * zoom), px((h + 36.0) * zoom)));
        let actions = actions(cx);
        let task = Surface::open(cx, SurfaceOptions::new(SurfaceKind::Widget, bounds), move |surface, window, cx| {
            WidgetWindow::new(surface, kind, at, ghost, actions, window, cx)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |d, cx| d.opened(kind, result, cx));
        })
        .detach();
    }

    /// The widget fades out, then its window closes.
    fn close(&mut self, kind: WidgetKind, cx: &mut Context<Self>) {
        let Some(handle) = self.windows.remove(&kind) else { return };
        let Ok(gone) = handle.update(cx, |w, _, cx| w.leave(cx)) else { return };
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(gone).await;
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        })
        .detach();
    }

    fn opened(&mut self, kind: WidgetKind, result: anyhow::Result<WindowHandle<WidgetWindow>>, cx: &mut Context<Self>) {
        self.opening.remove(&kind);
        let handle = match result {
            Ok(handle) => handle,
            Err(e) => {
                eprintln!("desktop widget not opened: {e:?}");
                return;
            }
        };
        let wanted = Store::of(cx).config.widget_on_desktop(kind);
        let ghost = self.ghost.as_ref().filter(|g| g.kind == kind).map(|g| (g.at, g.shown, g.dropped));
        if !wanted && ghost.is_none() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            return;
        }
        self.windows.insert(kind, handle);
        if let Some((at, shown, dropped)) = ghost {
            let _ = handle.update(cx, |w, _, cx| {
                w.move_to(at, cx);
                if !shown {
                    w.hide();
                }
            });
            if dropped {
                self.settle_ghost(cx);
            }
        }
        self.push_views(cx);
    }

    /// Card rects of every widget but `except`, physical px (snapping targets).
    pub fn card_rects(&self, except: WidgetKind, cx: &App) -> Vec<Frame> {
        self.windows
            .iter()
            .filter(|(k, _)| **k != except)
            .filter_map(|(_, h)| h.read(cx).ok().filter(|w| !w.ghost).map(|w| w.card_rect(cx)))
            .collect()
    }

    // ---- Drag out of the hub ------------------------------------------------------------------

    /// The hub's drag left its window: a live ghost of the card follows the pointer, its card
    /// top-left at `at` (physical px).
    pub fn drag_out(&mut self, kind: WidgetKind, at: (i32, i32), cx: &mut Context<Self>) {
        if Store::of(cx).config.widget_on_desktop(kind) {
            return;
        }
        match &mut self.ghost {
            Some(ghost) if ghost.kind == kind => {
                ghost.at = at;
                ghost.shown = true;
            }
            _ => self.ghost = Some(Ghost { kind, at, shown: true, dropped: false }),
        }
        match self.windows.get(&kind) {
            Some(handle) => {
                let _ = handle.update(cx, |w, window, cx| {
                    w.move_to(at, cx);
                    if !w.surface().is_visible() {
                        w.show(window);
                    }
                });
            }
            None if !self.opening.contains(&kind) => self.open(kind, WidgetSize::default(), at, true, cx),
            None => {}
        }
    }

    /// The drag came back over the hub: the ghost hides (the card reorders in the panel again).
    pub fn drag_back(&mut self, kind: WidgetKind, cx: &mut Context<Self>) {
        let Some(ghost) = self.ghost.as_mut().filter(|g| g.kind == kind) else { return };
        ghost.shown = false;
        if let Some(handle) = self.windows.get(&kind) {
            let _ = handle.update(cx, |w, _, _| w.hide());
        }
    }

    /// Dropped outside the hub: the ghost becomes the desktop widget, saved where it is.
    pub fn drop_ghost(&mut self, kind: WidgetKind, cx: &mut Context<Self>) {
        let Some(ghost) = self.ghost.as_mut().filter(|g| g.kind == kind) else { return };
        ghost.dropped = true;
        if self.windows.contains_key(&kind) {
            self.settle_ghost(cx);
        }
    }

    /// The drag ended over the hub or was abandoned: the ghost goes away.
    pub fn cancel_ghost(&mut self, cx: &mut Context<Self>) {
        let Some(ghost) = self.ghost.take() else { return };
        if !Store::of(cx).config.widget_on_desktop(ghost.kind) {
            self.close(ghost.kind, cx);
        }
    }

    fn settle_ghost(&mut self, cx: &mut Context<Self>) {
        let Some(ghost) = self.ghost.take() else { return };
        let Some(handle) = self.windows.get(&ghost.kind).copied() else { return };
        let Ok(rect) = handle.update(cx, |w, _, cx| {
            w.move_to(ghost.at, cx);
            w.settle(cx);
            w.card_rect(cx)
        }) else {
            return;
        };
        let Some((display, x, y)) = desktop::locate(rect, &native::displays()) else { return };
        let kind = ghost.kind;
        edit(cx, |c| {
            c.move_widget_to_desktop(DesktopWidget { kind, display, x, y, size: WidgetSize::default(), locked: false })
        });
    }

    // ---- Menu commands ------------------------------------------------------------------------

    /// Top-right stacked placement on the primary display, under any desktop widgets already there.
    fn default_placement(&self, kind: WidgetKind, cx: &App) -> Option<DesktopWidget> {
        let displays = native::displays();
        let display = displays.first()?;
        let scale = display.dpi.max(1) as f32 / 96.0;
        let zoom = Theme::widget(cx).tokens().ui_scale;
        let preset = WidgetSize::default();
        let (card_w, card_h) = preset.size_for(kind);
        let width = (card_w * zoom * scale).round() as i32;
        let height = (card_h * zoom * scale).round() as i32;
        let gap = (GAP * zoom * scale).round() as i32;
        let x = display.work.x + display.work.width - gap - width;
        let mut y = display.work.y + gap;
        for rect in self.card_rects(kind, cx) {
            if rect.x < x + width && x < rect.x + rect.width {
                y = y.max(rect.y + rect.height + gap);
            }
        }
        let (display, x, y) = desktop::locate(Frame::new(x, y, width, height), &displays)?;
        Some(DesktopWidget { kind, display, x, y, size: preset, locked: false })
    }

    /// Places `kind` on the desktop at the top-right stacked slot without changing panel or dock
    /// flags.
    pub fn add_to_desktop(kind: WidgetKind, cx: &mut App) {
        let Some(desktop) = Self::get(cx) else { return };
        if let Some(placement) = desktop.read(cx).default_placement(kind, cx) {
            edit(cx, |c| c.set_widget_desktop(placement));
        }
    }

    /// Removes `kind` from the desktop only, preserving its saved data, panel and dock state.
    pub fn remove_from_desktop(kind: WidgetKind, cx: &mut App) {
        edit(cx, |c| c.remove_desktop_widget(kind));
    }

    pub fn save_place(&mut self, kind: WidgetKind, rect: Frame, cx: &mut Context<Self>) {
        let Some((display, x, y)) = desktop::locate(rect, &native::displays()) else { return };
        edit(cx, |c| {
            c.edit_desktop_widget(kind, |w| {
                w.display = display;
                w.x = x;
                w.y = y;
            })
        });
    }

    pub fn toggle_lock(&mut self, kind: WidgetKind, cx: &mut Context<Self>) {
        edit(cx, |c| c.edit_desktop_widget(kind, |w| w.locked = !w.locked));
    }

    pub fn set_size(&mut self, kind: WidgetKind, size: WidgetSize, cx: &mut Context<Self>) {
        edit(cx, |c| c.edit_desktop_widget(kind, |w| w.size = size));
    }
}

/// Where a saved widget goes on the current displays (card top-left, physical px).
fn place_of(widget: &DesktopWidget, displays: &[Display], cx: &App) -> (i32, i32) {
    let zoom = Theme::widget(cx).tokens().ui_scale;
    let scale = displays
        .iter()
        .find(|d| d.id == widget.display)
        .or(displays.first())
        .map_or(1.0, |d| d.dpi.max(1) as f32 / 96.0);
    let (w, h) = widget.size.size_for(widget.kind);
    let size = ((w * zoom * scale).round() as i32, (h * zoom * scale).round() as i32);
    desktop::resolve(widget, size, displays).map_or((0, 0), |(x, y, _)| (x, y))
}

/// A desktop widget's controls ask the hub, which can take focus and text input.
fn actions(cx: &App) -> Actions {
    let sets = cx.global::<Inputs>().clone();
    Actions {
        open_set: Rc::new(move |set_id, _, _| sets.send(Input::Hub(HubRequest::OpenSet(set_id)))),
        // The release that ends a move never reaches the card.
        clicked: Rc::new(|_| true),
    }
}

/// Edits the config and tells every surface (as the hub does).
fn edit<R>(cx: &mut App, f: impl FnOnce(&mut Config) -> R) -> R {
    let (result, changes) = cx.update_global(|store: &mut Store, _| store.edit(f));
    cx.global::<Inputs>().send(Input::StoreEdited(changes));
    result
}

/// Seconds since local midnight.
fn seconds_into_day() -> u64 {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    u64::from(now.wHour) * 3600 + u64::from(now.wMinute) * 60 + u64::from(now.wSecond)
}

/// The longest stretch between date checks.
const DATE_CHECK: Duration = Duration::from_secs(5 * 60);

/// How long to wait before looking at the date again: until just past midnight, in stretches of
/// at most [`DATE_CHECK`].
fn midnight_wait(into_day: u64) -> Duration {
    Duration::from_secs((86_400 - into_day.min(86_399) + 2).min(DATE_CHECK.as_secs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_is_checked_in_short_stretches_and_just_after_midnight() {
        assert_eq!(midnight_wait(0), DATE_CHECK, "never one 24 h sleep");
        assert_eq!(midnight_wait(12 * 3600), DATE_CHECK);
        assert_eq!(midnight_wait(86_400 - 100), Duration::from_secs(102));
        assert_eq!(midnight_wait(86_399), Duration::from_secs(3));
        assert_eq!(midnight_wait(90_000), Duration::from_secs(3), "a clock reading past a 24 h day");
    }
}
