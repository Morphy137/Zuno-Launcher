//! The hub, Zuno's main window (ported from the former `Main.svelte` and its components).
//! A Mica `Hub` surface with the shared title bar holds the Pinned grid (sets as
//! folders, drag reorder), search results, the All apps view, the Recent drawer, the search footer and
//! the widgets panel (expanded or folded into a rail); the set overlay and menus sit on top.
//!
//! The window behaves like any Windows app: it opens, minimizes and restores with Windows' own
//! motions and its taskbar button minimizes it while it is active; Close hides it back to the dock.
//! It opens under the dock until the user has a placement; its size and position are the user's
//! and are saved on hide and quit. Nothing runs while it is hidden: data is rebuilt on show and on
//! changes while shown.

mod decoration;
mod home;
pub(crate) mod launch;
mod material;
mod native;
mod panel;
mod part;
mod set_overlay;
mod settings;
mod shelf;
mod sort;
pub(crate) mod ui;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui_base::input::InputEvent;
use zuno_core::{
    config::{Config, Item, MainWindow, SectionPrefs},
    dialog::{self, PickKind},
    dock::{
        media::MediaInfo,
        winevents::{self, Watcher, WinEvent},
    },
    geometry::{Rect, phys},
    hub::{self as model, HubModel, ItemView, RunningSetView, SearchResult, WidgetView},
    placement::{
        native as displays,
        session::{Progress, Report},
    },
    platform,
    tokens::{DurationToken, EasingToken},
    widgets::{self, WidgetKind},
};
use zuno_shell::{
    Surface, SurfaceKind, SurfaceOptions,
    gpui::{
        self, App, BorrowAppContext as _, Bounds, Context, Entity, FocusHandle, Focusable as _,
        InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent,
        ParentElement as _, Pixels, Point, Render, SharedString, StyleRefinement, Styled as _, Task, Window,
        WindowHandle, actions, div, point, prelude::FluentBuilder as _, px, size,
    },
};
use zuno_ui::{
    InputState, Theme,
    actions::ShowContextMenu,
    components::{ContextMenu, MenuEntry, SearchInput, TitleBar},
    i18n::{t, t_with},
    motion::Transition,
    theme::{TextSize, hsla},
};

use self::{
    launch::SetRuntime,
    sort::{Comers, Drag, Flip},
    ui::NavTargets,
};
use crate::{
    app::{Input, Inputs},
    state::{Changes, Store},
    widgets::{Desktop, live},
};

/// Key context of the hub's root: its own bindings sit below every component's.
const CONTEXT: &str = "ZunoHub";
/// Frame interval of the width motion.
const FRAME: Duration = Duration::from_millis(8);
/// A launch error stays this long in the footer.
const NOTICE: Duration = Duration::from_secs(4);
/// Coalesces bursts of window events into one running-sets refresh.
const WINDOWS_SETTLE: Duration = Duration::from_millis(60);
/// Widths of the widgets panel and of the rail (logical px), and the divider before them.
const PANEL_WIDTH: f32 = 280.0;
const RAIL_WIDTH: f32 = 80.0;
/// Pointer must travel this far past the hub viewport edge (logical px, scaled) before a dragged
/// widget detaches onto the desktop, so vertical reordering near the edge does not eject it.
const DETACH_MARGIN: f32 = 28.0;

actions!(zuno_hub, [Escape, NavUp, NavDown, NavLeft, NavRight, MoveWidgetUp, MoveWidgetDown, ShrinkWidget, GrowWidget]);

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Escape, Some(CONTEXT)),
        KeyBinding::new("menu", ShowContextMenu, Some(CONTEXT)),
        KeyBinding::new("shift-f10", ShowContextMenu, Some(CONTEXT)),
        KeyBinding::new("up", NavUp, Some(CONTEXT)),
        KeyBinding::new("down", NavDown, Some(CONTEXT)),
        KeyBinding::new("left", NavLeft, Some(CONTEXT)),
        KeyBinding::new("right", NavRight, Some(CONTEXT)),
        KeyBinding::new("alt-up", MoveWidgetUp, Some(CONTEXT)),
        KeyBinding::new("alt-down", MoveWidgetDown, Some(CONTEXT)),
        KeyBinding::new("alt-shift-up", ShrinkWidget, Some(CONTEXT)),
        KeyBinding::new("alt-shift-down", GrowWidget, Some(CONTEXT)),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    AllApps,
}

/// What a context menu is about; its entries are built while rendering.
#[derive(Clone, Debug)]
pub enum MenuSpec {
    Grid,
    /// An item; `pinned` is its index when the menu opens from the Pinned grid.
    Item {
        item: ItemView,
        pinned: Option<usize>,
    },
    Set {
        set_id: String,
        pinned: Option<usize>,
    },
    SetItem {
        set_id: String,
        item: ItemView,
    },
    SetMore {
        set_id: String,
    },
    Widget {
        kind: WidgetKind,
        target: Option<crate::widgets::MenuTarget>,
    },
}

#[derive(Clone, Debug)]
struct Menu {
    open: bool,
    at: Point<Pixels>,
    spec: MenuSpec,
    /// What had focus when the menu opened; it gets it back on close.
    return_to: Option<FocusHandle>,
}

/// Inside the set overlay: the items grid, the app picker or the layout panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetMode {
    Items,
    Picker,
    Layout,
}

struct SetDraft {
    view: model::SetView,
    item: Option<Item>,
}

pub struct SetUi {
    draft: Option<SetDraft>,
    deleting: Option<String>,
    deleted: Option<zuno_core::config::DeletedSet>,
    /// The open set; `shown` keeps the last one while the overlay plays its exit.
    pub open: Option<String>,
    pub shown: Option<String>,
    pub mode: SetMode,
    pub renaming: bool,
    pub rename: Entity<InputState>,
    pub pick: Entity<InputState>,
    pub save_note: Option<SharedString>,
    /// The folder tile the overlay grows out of (window px).
    pub tile: Option<Bounds<Pixels>>,
    /// A new slot on every open, even when the previous folder is still closing.
    opening: usize,
}

/// Window state of the width motion and of the first show.
#[derive(Default)]
struct Motion {
    resize_gen: u64,
    /// Where the running width motion ends.
    resize_target: Option<Rect>,
    /// The saved placement was maximized: the first show maximizes again.
    restore_maximized: bool,
    /// Left column width held while the window changes width (logical px).
    held_left: Option<f32>,
    /// The last input.
    touched: Option<Instant>,
}

pub struct Hub {
    surface: Surface,
    hwnd: isize,
    model: HubModel,
    widgets: Vec<WidgetView>,
    running: Vec<RunningSetView>,
    runtime: SetRuntime,
    media: Option<MediaInfo>,
    /// Decoded artwork of the current media session: generation and image.
    art: crate::widgets::Artwork,
    decoration_art: decoration::Art,
    search: Entity<InputState>,
    query: String,
    results: Vec<SearchResult>,
    page: Page,
    menu: Option<Menu>,
    set: SetUi,
    /// The add-widget picker.
    picker_open: bool,
    /// Rail or panel as last chosen here, ahead of the config.
    collapsed_choice: Option<bool>,
    notice: Option<SharedString>,
    notice_task: Option<Task<()>>,
    pin_drag: Option<Drag>,
    /// The cards of the panel.
    cards: HashMap<WidgetKind, Entity<part::Part>>,
    /// The side with the search, the home and All apps.
    left: Entity<part::Part>,
    widget_drag: Option<Drag>,
    /// The bottom edge of a card being dragged to another size.
    widget_resize: Option<shelf::Resize>,
    /// The dragged widget is outside the hub: its ghost follows the pointer on the desktop.
    widget_out: bool,
    pin_flip: Flip,
    pin_comers: Comers<model::PinnedView>,
    /// The same for the search results.
    result_flip: Flip,
    result_comers: Comers<()>,
    widget_flip: Flip,
    widget_shelf: shelf::Shelf,
    /// A drag just ended: the click it ends with must not open the tile.
    swallow_click: bool,
    motion: Motion,
    settings: settings::SettingsUi,
    /// The interface size the window is sized for.
    zoom_applied: f64,
    dock_zoom_applied: f64,
    windows_task: Option<Task<()>>,
    root_focus: FocusHandle,
    apps_focus: FocusHandle,
    backing: material::Backing,
    glide: material::ThemeGlide,
}

/// Opens the hub window hidden; it renders nothing until the first [`Hub::show`].
pub fn open(cx: &mut App) -> Task<anyhow::Result<WindowHandle<Hub>>> {
    bind_keys(cx);
    let zoom = Theme::of(cx).tokens().ui_scale;
    let width = Store::of(cx).config.hub.widgets.default_window_width() as f32 * zoom;
    let bounds = Bounds::centered(None, size(px(width), px(native::HEIGHT * zoom)), cx);
    let options = SurfaceOptions::new(SurfaceKind::Hub, bounds).hidden().title(t(cx, "main.title"));
    Surface::open(cx, options, Hub::new)
}

impl Hub {
    fn new(surface: Surface, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = this.update(cx, |hub, cx| hub.hide(window, cx));
            false
        });
        let search = SearchInput::state(window, cx);
        cx.subscribe_in(&search, window, |hub, state, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let query = state.read(cx).value().to_string();
                hub.set_query(query, cx);
            }
            InputEvent::PressEnter { .. } => hub.open_first_result(window, cx),
            _ => {}
        })
        .detach();
        let rename = SearchInput::state(window, cx);
        cx.subscribe_in(&rename, window, |hub, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => hub.commit_rename(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        })
        .detach();
        let pick = SearchInput::state(window, cx);
        cx.subscribe_in(&pick, window, |_, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        })
        .detach();
        let hwnd = surface.raw_handle();
        let settings = settings::SettingsUi::new(window, cx);
        let zoom_applied = f64::from(Theme::of(cx).tokens().ui_scale);
        let dock_zoom_applied = f64::from(crate::dock::DockTheme::of(cx).tokens().ui_scale);
        let restore_maximized = Store::of(cx).config.main_window.is_some_and(|m| m.maximized);
        let mut hub = Self {
            surface,
            hwnd,
            model: HubModel {
                pinned: Vec::new(),
                sets: Vec::new(),
                recent: Vec::new(),
                apps: Vec::new(),
                hidden: Vec::new(),
                catalog_ready: false,
            },
            widgets: Vec::new(),
            running: Vec::new(),
            runtime: SetRuntime::default(),
            media: None,
            art: Default::default(),
            decoration_art: Default::default(),
            search,
            query: String::new(),
            results: Vec::new(),
            page: Page::Home,
            menu: None,
            set: SetUi {
                open: None,
                shown: None,
                mode: SetMode::Items,
                draft: None,
                deleting: None,
                deleted: None,
                renaming: false,
                rename,
                pick,
                save_note: None,
                tile: None,
                opening: 0,
            },
            picker_open: false,
            collapsed_choice: None,
            notice: None,
            notice_task: None,
            pin_drag: None,
            cards: HashMap::new(),
            left: part::Part::new(cx),
            widget_drag: None,
            widget_resize: None,
            widget_out: false,
            pin_flip: Flip::default(),
            pin_comers: Comers::default(),
            result_flip: Flip::default(),
            result_comers: Comers::default(),
            widget_flip: Flip::default(),
            widget_shelf: shelf::Shelf::default(),
            swallow_click: false,
            motion: Motion { restore_maximized, ..Motion::default() },
            settings,
            zoom_applied,
            dock_zoom_applied,
            windows_task: None,
            root_focus: cx.focus_handle(),
            apps_focus: cx.focus_handle(),
            backing: material::Backing::default(),
            glide: material::ThemeGlide::new(cx),
        };
        hub.watch_transparency(window, cx);
        hub.apply_material(window, cx);
        hub.restore_placement(window, cx);
        for kind in WidgetKind::ALL {
            live::follow(kind, move |hub: &mut Hub, cx| hub.data_changed(kind, cx), cx);
        }
        // What changes in the hub may show in any part of it.
        cx.observe_self(|hub, cx| {
            hub.parts().for_each(|part| part.update(cx, |_, cx| cx.notify()));
        })
        .detach();
        hub
    }

    // ---- Visibility -----------------------------------------------------------------------------

    pub(crate) fn is_shown(&self) -> bool {
        self.surface.is_visible()
    }

    /// What draws on its own.
    fn parts(&self) -> impl Iterator<Item = &Entity<part::Part>> {
        std::iter::once(&self.left).chain(self.cards.values())
    }

    /// Whether widget data shows outside the panel's cards: in the rail or in Settings.
    fn draws_data(&self, cx: &App) -> bool {
        self.settings.open || self.widgets_collapsed(cx)
    }

    /// New data of a widget: only what shows it draws again.
    fn data_changed(&self, kind: WidgetKind, cx: &mut Context<Self>) {
        if !self.is_shown() {
            return;
        }
        match self.cards.get(&kind) {
            Some(card) if !self.draws_data(cx) => card.update(cx, |_, cx| cx.notify()),
            _ => cx.notify(),
        }
    }

    /// The hotkey and the dock's Open button, like a taskbar button: show a hidden hub, minimize
    /// the active one, bring back a minimized or covered one.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_shown() && !self.surface.is_minimized() && self.surface.is_foreground() {
            self.surface.minimize();
        } else {
            self.show(window, cx);
        }
    }

    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::perf::mark_hub_request();
        if self.is_shown() {
            zuno_core::window::desktop::activate(self.hwnd);
            return;
        }
        crate::catalog::reconcile_if_stale(cx);
        crate::update::window_opened(cx);
        self.refresh(cx);
        winevents::watch_windows(Watcher::Hub, true);
        self.watch_live(true, cx);
        self.place_for_show(window, cx);
        if std::mem::take(&mut self.motion.restore_maximized) {
            self.surface.show_maximized(window);
        } else {
            self.surface.show(window);
        }
        cx.on_next_frame(window, |_, _, _| crate::perf::mark_hub_revealed());
        self.sync_open_apps(cx);
        // The search waits for a click, typing or the Search action; the root takes the keys.
        window.focus(&self.root_focus, cx);
    }

    /// Keeps a hidden hub on screen before it shows; one the user never placed opens under the dock.
    fn place_for_show(&self, window: &Window, cx: &App) {
        if window.is_maximized() || self.surface.is_minimized() {
            return;
        }
        let Some(rect) = platform::window_rect(self.hwnd) else { return };
        let at = if Store::of(cx).config.main_window.is_some() {
            rect
        } else {
            let (left, top) =
                native::dock_anchor(rect.width(), f64::from(crate::dock::DockTheme::of(cx).tokens().ui_scale));
            Rect { left, top, right: left + rect.width(), bottom: top + rect.height() }
        };
        let at = native::inside(at, platform::work_area(self.hwnd));
        if at != rect {
            platform::move_window(self.hwnd, at);
        }
    }

    /// Esc with nothing left to close, the close button: hides the window (no taskbar button while
    /// hidden; the dock and the hotkey bring it back) and forgets the transient state (search, set,
    /// menus).
    pub fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.surface.is_visible() {
            return;
        }
        self.save_placement(window, cx);
        self.surface.hide();
        ui::clear_anchors(window, cx);
        self.watch_live(false, cx);
        winevents::watch_windows(Watcher::Hub, false);
        self.reset_view(window, cx);
        self.sync_open_apps(cx);
        self.art.clear(window);
        cx.notify();
    }

    /// Runs the width motion: `step(eased progress)` places the window every frame; starting
    /// another one cancels this one (its `done` never runs).
    fn run_motion(
        &mut self,
        transition: Transition,
        step: impl Fn(f64) -> Rect + 'static,
        done: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.motion.resize_gen += 1;
        let generation = self.motion.resize_gen;
        let hwnd = self.hwnd;
        if transition.duration.is_zero() {
            platform::move_window(hwnd, step(1.0));
            done(self, window, cx);
            return;
        }
        let start = Instant::now();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let alive = this.update(cx, |hub, _| hub.motion.resize_gen == generation).unwrap_or(false);
                if !alive {
                    return;
                }
                let elapsed = start.elapsed();
                platform::move_window(hwnd, step(f64::from(transition.progress(elapsed))));
                if elapsed >= transition.duration {
                    break;
                }
                cx.background_executor().timer(FRAME).await;
            }
            let _ = this.update_in(cx, |hub, window, cx| {
                if hub.motion.resize_gen == generation {
                    done(hub, window, cx);
                }
            });
        })
        .detach();
    }

    fn zoom(&self, cx: &App) -> f64 {
        f64::from(Theme::of(cx).tokens().ui_scale)
    }

    fn apply_min_size(&self, cx: &App) {
        let zoom = Theme::of(cx).tokens().ui_scale;
        self.surface.set_min_size(Some((native::MIN_WIDTH * zoom, native::MIN_HEIGHT * zoom)));
    }

    /// Puts the hidden window where it was saved (converted to the current scale, kept on screen).
    fn restore_placement(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.apply_min_size(cx);
        let scale = f64::from(self.surface.scale());
        let zoom = self.zoom(cx);
        let (dx, dy) = self.surface.client_offset();
        let Some(saved) = Store::of(cx).config.main_window else {
            // GPUI creates the window at the system's default size and only sizes it on its own
            // later: the opening motion would keep the default one.
            let width = Store::of(cx).config.hub.widgets.default_window_width() as f32;
            platform::move_window(self.hwnd, native::default_rect(width, zoom, scale, (2 * dx, dy + dx)));
            return;
        };
        let min = (
            phys(f64::from(native::MIN_WIDTH) * zoom, scale) + 2 * dx,
            phys(f64::from(native::MIN_HEIGHT) * zoom, scale) + dy + dx,
        );
        let rect = native::restored(saved, scale, min, platform::work_area(self.hwnd));
        platform::move_window(self.hwnd, rect);
    }

    /// Remembers where the user left the window (restore bounds when maximized or minimized).
    fn save_placement(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(rect) = platform::restore_rect(self.hwnd) else { return };
        let placement = Some(MainWindow {
            x: rect.left,
            y: rect.top,
            width: rect.width(),
            height: rect.height(),
            scale: f64::from(self.surface.scale()),
            maximized: platform::restores_maximized(self.hwnd),
        });
        if Store::of(cx).config.main_window != placement {
            edit(cx, |c| c.main_window = placement);
        }
    }

    /// Saves the placement before Zuno quits.
    pub fn before_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.surface.is_visible() {
            self.save_placement(window, cx);
        }
    }

    fn reset_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.query.clear();
        self.results.clear();
        self.page = Page::Home;
        self.menu = None;
        self.picker_open = false;
        self.drop_dialogs();
        self.reset_settings_view(cx);
        self.pin_drag = None;
        self.widget_drag = None;
        self.widget_resize = None;
        if std::mem::take(&mut self.widget_out)
            && let Some(desktop) = Desktop::get(cx)
        {
            desktop.update(cx, |d, cx| d.cancel_ghost(cx));
        }
        self.pin_flip.reset();
        self.pin_comers = Comers::default();
        self.widget_flip.reset();
        self.widget_shelf.reset();
    }

    /// Closes the set popup without animation or focus: another page
    /// is about to take over.
    fn drop_dialogs(&mut self) {
        if let Some(set_id) = self.set.open.take() {
            self.runtime.clear_finished(&set_id);
        }
        self.set.shown = None;
        self.set.draft = None;
        self.set.deleting = None;
        self.set.deleted = None;
        self.set.mode = SetMode::Items;
        self.set.save_note = None;
        self.set.renaming = false;
    }

    /// A desktop Running sets widget was clicked: the hub shows with that set open.
    pub fn show_set(&mut self, set_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        self.reset_settings_view(cx);
        self.drop_dialogs();
        self.open_set(set_id, None, false, window, cx);
    }

    /// A desktop widget's Settings: the hub shows on that widget's page.
    pub fn show_widget_settings(&mut self, kind: WidgetKind, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        self.drop_dialogs();
        self.open_widget_settings(kind, window, cx);
    }

    /// A Subscriptions card was clicked: Settings › Widgets › Subscriptions on that entry (or a new one).
    pub fn show_subscription(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        self.drop_dialogs();
        self.open_widget_settings(WidgetKind::Subscriptions, window, cx);
        self.edit_subscription(id, window, cx);
    }

    /// An action key's Search: the home page with an empty, focused search box.
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    pub fn show_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        self.reset_settings_view(cx);
        self.drop_dialogs();
        self.page = Page::Home;
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.set_query(String::new(), cx);
        self.focus_search(window, cx);
    }

    /// An action key's Settings.
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    pub fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        self.drop_dialogs();
        self.open_settings(window, cx);
    }

    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.search.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    pub(super) fn close_all_apps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::Home;
        if self.apps_focus.contains_focused(window, cx) {
            window.focus(&self.root_focus, cx);
        }
        cx.notify();
    }

    // ---- Theme ------------------------------------------------------------------------------------

    pub fn theme_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_material(window, cx);
        self.blend_theme(window, cx);
        self.apply_min_size(cx);
        let zoom = self.zoom(cx);
        let from = std::mem::replace(&mut self.zoom_applied, zoom);
        let dock_zoom = f64::from(crate::dock::DockTheme::of(cx).tokens().ui_scale);
        let dock_from = std::mem::replace(&mut self.dock_zoom_applied, dock_zoom);
        if (zoom - from).abs() > f64::EPSILON || (dock_zoom - dock_from).abs() > f64::EPSILON {
            self.rescale(from, zoom, (dock_from, dock_zoom), window, cx);
        }
        self.settings.refresh(cx);
        cx.notify();
    }

    #[cfg(debug_assertions)]
    pub fn locale_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title(&t(cx, "main.title"));
        self.settings.refresh(cx);
        cx.notify();
    }

    /// Resizes the window for a new interface size, live.
    fn rescale(&mut self, from: f64, to: f64, dock_zoom: (f64, f64), window: &mut Window, cx: &mut Context<Self>) {
        if window.is_maximized() {
            return;
        }
        let Some(current) = platform::window_rect(self.hwnd) else { return };
        // A running width motion ends where it was heading.
        let base = self.motion.resize_target.unwrap_or(current);
        let (dx, dy) = self.surface.client_offset();
        let scale = f64::from(self.surface.scale());
        let width = native::rescaled_width(base, 2 * dx, scale, (from, to), platform::work_area(self.hwnd));
        let anchor = (native::dock_anchor(base.width(), dock_zoom.0).1, native::dock_anchor(width, dock_zoom.1).1);
        let target =
            native::rescaled(base, (2 * dx, dy + dx), scale, (from, to), anchor, platform::work_area(self.hwnd));
        let transition = if self.is_shown() {
            Transition::token(cx, DurationToken::Normal, EasingToken::Enter)
        } else {
            Transition::INSTANT
        };
        self.glide(current, target, transition, window, cx);
    }

    /// Grows or shrinks the window by `delta` logical px, keeping its left edge.
    fn widen(&mut self, delta: f64, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_maximized() {
            return;
        }
        let Some(from) = platform::window_rect(self.hwnd) else { return };
        let base = self.motion.resize_target.unwrap_or(from);
        let to = native::widened(base, phys(delta, f64::from(self.surface.scale())), platform::work_area(self.hwnd));
        let transition = Transition::token(cx, DurationToken::Fast, EasingToken::Enter);
        self.glide(from, to, transition, window, cx);
    }

    /// Moves the window's rectangle from `from` to `to` (the resize channel).
    fn glide(&mut self, from: Rect, to: Rect, transition: Transition, window: &mut Window, cx: &mut Context<Self>) {
        self.motion.resize_target = Some(to);
        cx.notify();
        self.run_motion(
            transition,
            move |p| native::lerp_rect(from, to, p),
            |hub, _, cx| {
                hub.motion.resize_target = None;
                hub.motion.held_left = None;
                cx.notify();
            },
            window,
            cx,
        );
    }

    /// Feeds read while a surface shows their widget.
    fn watch_live(&self, shown: bool, cx: &mut Context<Self>) {
        for kind in WidgetKind::ALL.into_iter().filter(|k| *k != WidgetKind::OpenApps) {
            let placed = shown && self.widgets.iter().any(|w| w.kind() == kind);
            live::set_shown(kind, live::Place::Hub, placed, cx);
        }
        self.sync_open_apps(cx);
    }

    // ---- Data -------------------------------------------------------------------------------------

    /// Rebuilds the view model from the store (and the running sets when their widget shows).
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let store = Store::of(cx);
        self.model = model::build(&store.config, &store.apps, &store.recent, &displays::displays());
        self.running = if panel_shows_running_sets(&store.config) {
            self.runtime.running(&store.config, &store.apps)
        } else {
            Vec::new()
        };
        self.widgets = model::widget_views(
            &store.config,
            &store.apps,
            &self.running,
            widgets::today(),
            crate::widgets::exchange::rates(cx),
        );
        self.widgets.retain(|w| crate::widgets::available(w.kind()));
        self.results = model::search(&self.model, &self.query);
        if self.collapsed_choice == Some(store.config.hub.widgets.collapsed) {
            self.collapsed_choice = None;
        }
        // A pushed state replaces a provisional order.
        if self.pin_drag.as_ref().is_some_and(|d| !d.active) {
            self.pin_drag = None;
        }
        if self.widget_drag.as_ref().is_some_and(|d| !d.active) {
            self.widget_drag = None;
        }
        if let Some(set_id) = &self.set.open
            && self.set.draft.is_none()
            && !self.model.sets.iter().any(|s| &s.id == set_id)
        {
            self.set.open = None;
        }
        self.settings.refresh(cx);
        self.sync_open_apps(cx);
        cx.notify();
    }

    /// Whether the Open apps card or rail icon can be seen here. Measuring costs more than reading
    /// a feed, so Settings and a minimized hub pause it too.
    fn sync_open_apps(&self, cx: &mut Context<Self>) {
        let shown = self.surface.is_visible()
            && !self.surface.is_minimized()
            && !self.settings.open
            && self.widgets.iter().any(|w| w.kind() == WidgetKind::OpenApps);
        live::set_shown(WidgetKind::OpenApps, live::Place::Hub, shown, cx);
    }

    pub fn store_changed(&mut self, changes: Changes, window: &mut Window, cx: &mut Context<Self>) {
        if changes.config {
            window.set_window_title(&t(cx, "main.title"));
        }
        if self.surface.is_visible() {
            self.refresh(cx);
            self.watch_live(true, cx);
        }
    }

    /// A catalog scan started or finished (Settings › Apps shows it).
    pub fn catalog_busy_changed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.settings.refresh(cx);
        cx.notify();
    }

    /// The look for a new Zuno moved on: the bottom bar and Settings show it.
    pub fn update_changed(&mut self, cx: &mut Context<Self>) {
        if self.is_shown() {
            self.left.update(cx, |_, cx| cx.notify());
            cx.notify();
        }
    }

    /// The Focus timer moved: redraw while visible.
    #[cfg(feature = "focus")]
    pub fn focus_changed(&mut self, cx: &mut Context<Self>) {
        self.data_changed(WidgetKind::Focus, cx);
    }

    pub fn set_media(&mut self, info: Option<MediaInfo>, _window: &mut Window, cx: &mut Context<Self>) {
        if self.media == info {
            return;
        }
        self.media = info;
        self.data_changed(WidgetKind::Media, cx);
    }

    /// Window changes while shown: the Running sets widget follows (coalesced).
    pub fn on_win_event(&mut self, event: WinEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(event, WinEvent::ForegroundMoved(_)) {
            self.sync_open_apps(cx);
        }
        if event != WinEvent::WindowsChanged
            || !self.surface.is_visible()
            || !panel_shows_running_sets(&Store::of(cx).config)
            || self.windows_task.is_some()
        {
            return;
        }
        self.windows_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(WINDOWS_SETTLE).await;
            let _ = this.update(cx, |hub, cx| {
                hub.windows_task = None;
                let store = Store::of(cx);
                let running = hub.runtime.running(&store.config, &store.apps);
                if running != hub.running {
                    hub.refresh(cx);
                }
            });
        }));
    }

    pub fn on_set_progress(&mut self, set_id: &str, progress: Progress, _window: &mut Window, cx: &mut Context<Self>) {
        self.runtime.on_progress(set_id, progress);
        cx.notify();
    }

    pub fn on_set_done(&mut self, set_id: &str, reports: &[Report], _window: &mut Window, cx: &mut Context<Self>) {
        self.runtime.on_done(set_id, reports);
        if self.surface.is_visible() {
            self.refresh(cx);
        }
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        if query == self.query {
            return;
        }
        self.query = query;
        self.results = model::search(&self.model, &self.query);
        // Typing leaves the All apps list: results always show on the home layer.
        if !self.query.trim().is_empty() {
            self.page = Page::Home;
        }
        cx.notify();
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn widgets_collapsed(&self, cx: &App) -> bool {
        self.collapsed_choice.unwrap_or(Store::of(cx).config.hub.widgets.collapsed)
    }

    // ---- Commands ---------------------------------------------------------------------------------

    fn notice(&mut self, message: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = Some(message);
        self.notice_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(NOTICE).await;
            let _ = this.update(cx, |hub, cx| {
                hub.notice = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Launches an item off the UI thread and records it in Recent.
    fn launch(&mut self, id: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.swallow_click) {
            return;
        }
        let Some(item) = Store::of(cx).find_item(id) else { return };
        let name = name.to_string();
        let task = cx.background_executor().spawn({
            let item = item.clone();
            async move { zuno_core::launch::launch(&item) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |hub, window, cx| match result {
                Ok(()) => {
                    cx.update_global(|store: &mut Store, _| store.record_launch(&item));
                    cx.global::<Inputs>().send(Input::StoreEdited(Changes { recent: true, ..Changes::default() }));
                }
                Err(e) => {
                    eprintln!("launch {name} failed: {e}");
                    let message = t_with(cx, "error.launch", &[("name", &name)]);
                    hub.notice(message, window, cx);
                }
            });
        })
        .detach();
    }

    fn open_first_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.results.first().cloned() {
            Some(SearchResult::Set { set_id, .. }) => self.open_set(&set_id, None, false, window, cx),
            Some(SearchResult::Item(item)) => self.launch(&item.id, &item.name, window, cx),
            None => {}
        }
    }

    fn pin(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(item) = Store::of(cx).find_item(id) {
            edit(cx, |c| c.pin(item));
        }
    }

    fn create_set(&mut self, item: Option<Item>, window: &mut Window, cx: &mut Context<Self>) {
        let name = t(cx, "set.new").to_string();
        self.set.draft = Some(SetDraft {
            view: model::SetView { id: String::new(), name, items: vec![], layout: vec![], layout_monitors: 0 },
            item,
        });
        self.swallow_click = false;
        self.open_set("", None, true, window, cx);
    }

    fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.set.draft.is_some() {
            self.close_set(window, cx);
        } else {
            self.set.renaming = false;
            window.focus(&self.root_focus, cx);
            cx.notify();
        }
    }

    fn add_to_set(&mut self, set_id: &str, item_id: &str, cx: &mut Context<Self>) {
        if let Some(item) = Store::of(cx).find_item(item_id) {
            edit(cx, |c| c.add_to_set(set_id, item));
        }
    }

    /// Asks for a folder or script with the native dialog (off the UI thread) and pins it or
    /// adds it to a set.
    fn add_path(&mut self, kind: PickKind, set_id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let title = t(cx, if kind == PickKind::Folder { "dialog.pick.folder" } else { "dialog.pick.script" });
        let owner = self.hwnd;
        let task = cx.background_executor().spawn(async move { dialog::pick(kind, owner, &title) });
        cx.spawn_in(window, async move |_, cx| {
            let Some(path) = task.await else { return };
            let item = if kind == PickKind::Folder { Item::folder(&path) } else { Item::script(&path) };
            cx.update(|_, cx| {
                edit(cx, |c| match &set_id {
                    Some(set_id) => c.add_to_set(set_id, item),
                    None => c.pin(item),
                })
            })
            .ok();
        })
        .detach();
    }

    fn decoration_safe_area(&self, window: &Window, cx: &App) -> Bounds<Pixels> {
        let viewport = window.viewport_size();
        let zoom = self.zoom(cx) as f32;
        let maximized = window.is_maximized();
        let panel = if maximized || !self.widgets_collapsed(cx) { PANEL_WIDTH } else { RAIL_WIDTH };
        let left = self.motion.held_left.map(px).unwrap_or(viewport.width - px(panel * zoom + 1.0));
        let left = if maximized {
            left
        } else {
            let (frame, _) = self.surface.client_offset();
            decoration::stable_left(left, platform::work_area(self.hwnd).width(), 2 * frame, self.surface.scale(), zoom)
        };
        decoration::safe_area(viewport, left, zoom)
    }

    fn decoration_reference(&self, window: &Window, safe: Bounds<Pixels>, cx: &App) -> zuno_shell::gpui::Size<Pixels> {
        let viewport = window.viewport_size();
        if window.is_maximized() {
            viewport
        } else {
            size(safe.size.width + px(PANEL_WIDTH * self.zoom(cx) as f32 + 1.0), viewport.height)
        }
    }

    fn set_section(&mut self, recent: bool, f: impl FnOnce(&mut SectionPrefs), cx: &mut Context<Self>) {
        edit(cx, |c| f(if recent { &mut c.hub.recent } else { &mut c.hub.all_apps }));
    }

    /// Expands the widgets panel or folds it into the rail: the window grows or shrinks by the
    /// width difference only, its left edge kept; the left column holds its width meanwhile so
    /// only the right edge travels.
    fn set_widgets_collapsed(&mut self, collapsed: bool, window: &mut Window, cx: &mut Context<Self>) {
        if collapsed == self.widgets_collapsed(cx) {
            return;
        }
        self.picker_open = false;
        let zoom = self.zoom(cx);
        let delta = f64::from(if collapsed { RAIL_WIDTH - PANEL_WIDTH } else { PANEL_WIDTH - RAIL_WIDTH }) * zoom;
        self.collapsed_choice = Some(collapsed);
        edit(cx, |c| c.hub.widgets.collapsed = collapsed);
        if !window.is_maximized()
            && let Some(bounds) = ui::anchor_bounds(&"hub-left".into(), window, cx)
        {
            self.motion.held_left = Some(f32::from(bounds.size.width));
        }
        self.widen(delta, window, cx);
    }

    fn open_set(
        &mut self,
        set_id: &str,
        tile: Option<Bounds<Pixels>>,
        rename: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::take(&mut self.swallow_click) {
            return;
        }
        if !rename {
            self.set.draft = None;
        }
        self.runtime.clear_finished(set_id);
        self.set.open = Some(set_id.to_string());
        self.set.shown = Some(set_id.to_string());
        self.set.opening = self.set.opening.wrapping_add(1);
        self.set.tile = tile.or_else(|| ui::anchor_bounds(&tile_id(&format!("set:{set_id}")), window, cx));
        self.set.mode = SetMode::Items;
        self.set.save_note = None;
        self.set.renaming = false;
        self.menu = None;
        if rename {
            self.start_rename(window, cx);
        } else {
            window.focus(&self.root_focus, cx);
        }
        cx.notify();
    }

    fn close_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(set_id) = self.set.open.take() {
            self.runtime.clear_finished(&set_id);
        }
        self.set.mode = SetMode::Items;
        self.set.save_note = None;
        self.set.renaming = false;
        self.set.draft = None;
        self.pin_drag = None;
        self.swallow_click = false;
        window.focus(&self.root_focus, cx);
        cx.notify();
    }

    fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(set) = self.open_set_view() else { return };
        let name = set.name.clone();
        self.set.renaming = true;
        self.set.rename.update(cx, |s, cx| {
            s.set_text_align(gpui::TextAlign::Center, cx);
            s.set_value(name, window, cx);
            s.select_all(window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    fn commit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.set.rename.read(cx).value().trim().to_string();
        if !self.set.renaming || name.is_empty() {
            return;
        }
        self.set.renaming = false;
        if let Some(draft) = self.set.draft.take() {
            self.set.deleted = None;
            let id = edit(cx, |c| {
                let id = c.create_set(&name);
                if let Some(item) = draft.item {
                    c.add_to_set(&id, item);
                }
                id
            });
            self.set.open = Some(id.clone());
            self.set.shown = Some(id);
            self.refresh(cx);
        } else if let Some(set) = self.open_set_view()
            && name != set.name
        {
            let id = set.id.clone();
            edit(cx, |c| c.rename_set(&id, &name));
        }
        window.focus(&self.root_focus, cx);
        cx.notify();
    }

    fn open_set_view(&self) -> Option<&model::SetView> {
        if let Some(draft) = &self.set.draft {
            return Some(&draft.view);
        }
        let id = self.set.open.as_ref().or(self.set.shown.as_ref())?;
        self.model.sets.iter().find(|s| &s.id == id)
    }

    pub fn launch_set(&mut self, set_id: &str, cx: &mut Context<Self>) {
        let store = Store::of(cx);
        let Some(set) = store.config.set(set_id).cloned() else { return };
        let apps = store.apps.clone();
        let inputs = cx.global::<Inputs>().clone();
        self.runtime.launch(&set, &apps, inputs);
        cx.notify();
    }

    /// Opens a set on its layout panel (a set folder's menu, or the open folder's).
    fn edit_set_layout(&mut self, set_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_set(set_id, None, false, window, cx);
        if self.set.open.as_deref() == Some(set_id) {
            self.set.mode = SetMode::Layout;
            window.focus(&self.root_focus, cx);
            cx.notify();
        }
    }

    /// The open folder's menu. An item's own right click bubbles up to the folder, so it wins.
    fn open_set_menu(&mut self, at: Point<Pixels>, set_id: &str, cx: &mut Context<Self>) {
        if self.menu.as_ref().is_some_and(|m| m.open && matches!(m.spec, MenuSpec::SetItem { .. })) {
            return;
        }
        self.open_menu(at, MenuSpec::SetMore { set_id: set_id.to_string() }, cx);
    }

    fn save_layout(&mut self, set_id: &str, cx: &mut Context<Self>) {
        let store = Store::of(cx);
        let Some(set) = store.config.set(set_id).cloned() else { return };
        let apps = store.apps.clone();
        let (layout, saved) = self.runtime.capture_layout(&set, &apps);
        let total = set.items.len();
        edit(cx, |c| c.save_layout(&set.id, layout));
        self.set.save_note = Some(t_with(cx, "layout.savedCount", &[("saved", &saved), ("total", &total)]));
        cx.notify();
    }

    fn open_menu(&mut self, at: Point<Pixels>, spec: MenuSpec, cx: &mut Context<Self>) {
        if self.pin_drag.as_ref().is_some_and(|d| d.active) || self.widget_drag.as_ref().is_some_and(|d| d.active) {
            return;
        }
        // The opener's click after the press that closed this same menu toggles it closed.
        let same = self.menu.as_ref().is_some_and(|m| !m.open && format!("{:?}", m.spec) == format!("{spec:?}"));
        if zuno_ui::components::just_dismissed(&"hub-menu".into(), cx) && same && !matches!(spec, MenuSpec::Grid) {
            return;
        }
        self.menu = Some(Menu { open: true, at, spec, return_to: None });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            menu.open = false;
            // The menu held focus; without this the hub's keys (Esc, arrows) would go nowhere.
            match menu.return_to.take() {
                Some(handle) => window.focus(&handle, cx),
                None => window.focus(&self.root_focus, cx),
            }
        }
        cx.notify();
    }

    /// The context menu's entries for `spec` (`Main.svelte`'s `itemMenu` / `setMenu`,
    /// `SetDialog.svelte`'s item and ⋯ menus, the widget card menu).
    fn menu_entries(&self, spec: &MenuSpec, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let view = cx.entity().downgrade();
        let on = move |f: HubAction| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |hub, cx| f(hub, window, cx));
            }
        };
        let text = |key: &str| t(cx, key);
        let mut entries = Vec::new();
        let pinned_len = self.model.pinned.len();
        let moves = |entries: &mut Vec<MenuEntry>, key: String, index: usize| {
            if index > 0 {
                let k = key.clone();
                entries.push(
                    MenuEntry::new(
                        text("menu.moveLeft"),
                        on(Box::new(move |_, _, cx| {
                            edit(cx, |c| c.move_pinned(&k, index - 1));
                        })),
                    )
                    .separated(),
                );
            }
            if index + 1 < pinned_len {
                let entry = MenuEntry::new(
                    text("menu.moveRight"),
                    on(Box::new(move |_, _, cx| {
                        edit(cx, |c| c.move_pinned(&key, index + 1));
                    })),
                );
                entries.push(if index == 0 { entry.separated() } else { entry });
            }
        };
        let dock_entry = |set_id: &str| {
            let docked = Store::of(cx).config.set_in_dock(set_id);
            let id = set_id.to_string();
            MenuEntry::new(
                text(if docked { "menu.removeFromDock" } else { "menu.addToDock" }),
                on(Box::new(move |_, _, cx| edit(cx, |c| c.show_set_in_dock(&id, !docked)))),
            )
        };
        match spec.clone() {
            MenuSpec::Grid => {
                entries.push(
                    MenuEntry::new(
                        text("header.more.newSet"),
                        on(Box::new(|hub, window, cx| hub.create_set(None, window, cx))),
                    )
                    .glyph("plus"),
                );
                for (key, glyph, kind) in [
                    ("header.more.addFolder", "folder", PickKind::Folder),
                    ("header.more.addScript", "script", PickKind::Script),
                ] {
                    entries.push(
                        MenuEntry::new(
                            text(key),
                            on(Box::new(move |hub, window, cx| hub.add_path(kind, None, window, cx))),
                        )
                        .glyph(glyph),
                    );
                }
                let sections = &Store::of(cx).config.hub;
                entries.push(
                    MenuEntry::new(
                        text("section.recent"),
                        on(Box::new(|hub, _, cx| hub.set_section(true, |p| p.visible = !p.visible, cx))),
                    )
                    .checked(sections.recent.visible)
                    .separated(),
                );
                entries.push(
                    MenuEntry::new(
                        text("sections.allAppsAz"),
                        on(Box::new(|hub, _, cx| hub.set_section(false, |p| p.visible = !p.visible, cx))),
                    )
                    .checked(sections.all_apps.visible),
                );
            }
            MenuSpec::Item { item, pinned } => {
                let (id, name) = (item.id.clone(), item.name.clone());
                entries.push(MenuEntry::new(
                    text("menu.open"),
                    on(Box::new(move |hub, window, cx| hub.launch(&id, &name, window, cx))),
                ));
                let is_pinned = Store::of(cx).config.is_pinned(&item.id);
                let id = item.id.clone();
                entries.push(if is_pinned {
                    MenuEntry::new(
                        text("menu.unpin"),
                        on(Box::new(move |_, _, cx| {
                            edit(cx, |c| c.unpin(&id));
                        })),
                    )
                } else {
                    MenuEntry::new(text("menu.pin"), on(Box::new(move |hub, _, cx| hub.pin(&id, cx))))
                });
                if let Some(index) = pinned {
                    moves(&mut entries, item.id.clone(), index);
                }
                for (i, set) in self.model.sets.iter().enumerate() {
                    let (set_id, item_id) = (set.id.clone(), item.id.clone());
                    let entry = MenuEntry::new(
                        t_with(cx, "menu.addToSet", &[("name", &set.name)]),
                        on(Box::new(move |hub, _, cx| hub.add_to_set(&set_id, &item_id, cx))),
                    );
                    entries.push(if i == 0 { entry.separated() } else { entry });
                }
                let item_id = item.id.clone();
                let new_set = MenuEntry::new(
                    text("menu.addToNewSet"),
                    on(Box::new(move |hub, window, cx| {
                        if let Some(item) = Store::of(cx).find_item(&item_id) {
                            hub.create_set(Some(item), window, cx);
                        }
                    })),
                );
                entries.push(if self.model.sets.is_empty() { new_set.separated() } else { new_set });
                // Catalog apps outside the Pinned grid can be hidden from All apps and search.
                let in_catalog = self.model.apps.iter().any(|a| a.id == item.id);
                if pinned.is_none() && item.kind == model::ItemKind::App && in_catalog {
                    let id = item.id.clone();
                    entries.push(
                        MenuEntry::new(
                            text("menu.hide"),
                            on(Box::new(move |_, _, cx| {
                                edit(cx, |c| c.hide_app(&id));
                            })),
                        )
                        .separated(),
                    );
                }
            }
            MenuSpec::Set { set_id, pinned } => {
                let id = set_id.clone();
                entries.push(MenuEntry::new(
                    text("menu.open"),
                    on(Box::new(move |hub, window, cx| hub.open_set(&id, None, false, window, cx))),
                ));
                if self.model.sets.iter().any(|s| s.id == set_id && !s.items.is_empty()) {
                    let id = set_id.clone();
                    entries.push(MenuEntry::new(
                        text("set.editLayout"),
                        on(Box::new(move |hub, window, cx| hub.edit_set_layout(&id, window, cx))),
                    ));
                }
                if let Some(index) = pinned {
                    moves(&mut entries, format!("set:{set_id}"), index);
                }
                entries.push(dock_entry(&set_id));
                entries.push(
                    MenuEntry::new(
                        text("menu.deleteSet"),
                        on(Box::new(move |hub, _, cx| {
                            hub.set.deleting = Some(set_id.clone());
                            cx.notify();
                        })),
                    )
                    .danger()
                    .separated(),
                );
            }
            MenuSpec::SetItem { set_id, item } => {
                let (id, name) = (item.id.clone(), item.name.clone());
                entries.push(MenuEntry::new(
                    text("menu.open"),
                    on(Box::new(move |hub, window, cx| hub.launch(&id, &name, window, cx))),
                ));
                let id = item.id.clone();
                entries.push(
                    MenuEntry::new(
                        text("menu.removeFromSet"),
                        on(Box::new(move |_, _, cx| {
                            edit(cx, |c| c.remove_from_set(&set_id, &id));
                        })),
                    )
                    .separated(),
                );
            }
            MenuSpec::SetMore { set_id } => {
                if self.model.sets.iter().any(|s| s.id == set_id && !s.items.is_empty()) {
                    let id = set_id.clone();
                    entries.push(MenuEntry::new(
                        text("set.editLayout"),
                        on(Box::new(move |hub, window, cx| hub.edit_set_layout(&id, window, cx))),
                    ));
                }
                entries.push(dock_entry(&set_id));
                entries.push(
                    MenuEntry::new(
                        text("menu.deleteSet"),
                        on(Box::new(move |hub, _, cx| {
                            hub.set.deleting = Some(set_id.clone());
                            cx.notify();
                        })),
                    )
                    .danger(),
                );
            }
            MenuSpec::Widget { kind, target } => {
                let config = &Store::of(cx).config;
                let in_dock = config.widget_in_dock(kind);
                let on_desktop = config.widget_on_desktop(kind);
                let mut sep_next = false;
                if let Some(target) = target {
                    entries.push(MenuEntry::new(
                        text(target.label_key()),
                        on(Box::new(move |_, _, cx| target.clone().open(cx))),
                    ));
                    sep_next = true;
                }
                if has_settings(kind) {
                    let entry = MenuEntry::new(
                        text("widgets.settings"),
                        on(Box::new(move |hub, window, cx| hub.open_widget_settings(kind, window, cx))),
                    );
                    entries.push(if sep_next { entry.separated() } else { entry });
                    sep_next = false;
                }
                let dock_entry = MenuEntry::new(
                    text(if in_dock { "widgets.menu.removeFromDock" } else { "widgets.menu.showInDock" }),
                    on(Box::new(move |_, _, cx| {
                        edit(cx, |c| c.set_widget_dock(kind, !in_dock));
                    })),
                );
                if config.widget_in_panel(kind) && !config.hub.widgets.collapsed {
                    let current = config.widget_surfaces(kind).size;
                    for size in widgets::WidgetSize::ALL.into_iter().filter(|s| *s != current) {
                        let entry = MenuEntry::new(
                            text(crate::widgets::size_label(size)),
                            on(Box::new(move |_, _, cx| {
                                edit(cx, |c| c.set_widget_panel_size(kind, size));
                            })),
                        );
                        entries.push(if std::mem::take(&mut sep_next) { entry.separated() } else { entry });
                    }
                    sep_next = true;
                }
                entries.push(if sep_next { dock_entry.separated() } else { dock_entry });
                entries.push(MenuEntry::new(
                    text(if on_desktop { "widgets.menu.removeFromDesktop" } else { "widgets.desktop.place" }),
                    on(Box::new(move |_, _, cx| {
                        if on_desktop {
                            Desktop::remove_from_desktop(kind, cx);
                        } else {
                            Desktop::add_to_desktop(kind, cx);
                        }
                    })),
                ));
                entries.push(
                    MenuEntry::new(
                        text("widgets.menu.removeFromPanel"),
                        on(Box::new(move |_, _, cx| {
                            edit(cx, |c| c.set_widget_panel(kind, false));
                        })),
                    )
                    .separated(),
                );
            }
        }
        entries
    }

    // ---- Keys -------------------------------------------------------------------------------------

    /// Esc closes the innermost layer first (`Main.svelte`, `SetDialog.svelte`); menus,
    /// flyouts and dialogs handle their own Esc while they hold focus.
    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if self.set.deleting.take().is_some() {
            window.focus(&self.root_focus, cx);
            cx.notify();
        } else if self.set.open.is_some() {
            if self.set.renaming {
                self.cancel_rename(window, cx);
            } else if self.set.mode != SetMode::Items {
                self.set.mode = SetMode::Items;
                self.set.save_note = None;
                window.focus(&self.root_focus, cx);
                cx.notify();
            } else {
                self.close_set(window, cx);
            }
        } else if self.settings.quick.open {
            self.settings.quick.close();
            window.focus(&self.root_focus, cx);
            cx.notify();
        } else if self.settings.open {
            self.settings_escape(window, cx);
        } else if self.picker_open {
            self.picker_open = false;
            cx.notify();
        } else if self.menu.as_ref().is_some_and(|m| m.open) {
            self.close_menu(window, cx);
        } else if self.searching() {
            self.search.update(cx, |s, cx| s.set_value("", window, cx));
            self.set_query(String::new(), cx);
        } else if self.page == Page::AllApps {
            self.close_all_apps(window, cx);
        } else {
            self.hide(window, cx);
        }
    }

    /// Arrow keys move focus spatially across tiles and rows (`nav.ts`).
    fn navigate(&mut self, direction: (f32, f32), window: &mut Window, cx: &mut Context<Self>) {
        // Settings is one column of controls: Up and Down step through them.
        if self.settings.open {
            match direction.1 {
                y if y > 0.0 => window.focus_next(cx),
                y if y < 0.0 => window.focus_prev(cx),
                _ => {}
            }
            return;
        }
        let mut targets = cx.default_global::<NavTargets>().0.clone();
        targets.extend(self.parts().flat_map(|part| part.read(cx).nav.clone()));
        let search = self.search.read(cx).focus_handle(cx);
        let in_search = search.contains_focused(window, cx);
        // Horizontal arrows edit the query. Up moves spatially and Down jumps to the first result.
        if in_search && direction.1 == 0.0 {
            return;
        }
        // An open set popup owns the arrows: the tiles behind its scrim are out of reach.
        let popup = self.set.open.is_some().then(|| ui::anchor(&"hub-set-content".into(), cx));
        let rects: Vec<(gpui::ElementId, Bounds<Pixels>, FocusHandle)> = targets
            .into_iter()
            .filter_map(|id| {
                let bounds = ui::anchor_bounds(&id, window, cx)?;
                let focus = ui::anchor_focus(&id, window, cx)?;
                let reachable = match &popup {
                    Some(popup) => popup.is_some_and(|p| p.contains(&bounds.center())),
                    None => true,
                };
                reachable.then_some((id, bounds, focus))
            })
            .collect();
        let search_bounds = ui::anchor_bounds(&"hub-search".into(), window, cx);
        let from = if in_search {
            search_bounds.filter(|_| direction.1 < 0.0)
        } else {
            rects.iter().find(|(_, _, f)| f.is_focused(window)).map(|(_, b, _)| *b)
        };
        let Some(from) = from else {
            if let Some((_, _, focus)) = rects.first() {
                window.focus(focus, cx);
                cx.notify();
            }
            return;
        };
        let mut candidates: Vec<(f32, f32, f32, f32)> = rects.iter().map(|(_, b, _)| rect_tuple(*b)).collect();
        let mut origin = rect_tuple(from);
        if in_search {
            // Measure from the leading icon so Up reaches the leftmost column.
            origin.2 = origin.2.min(origin.3);
        }
        let no_overlay = self.set.open.is_none()
            && !self.settings.quick.open
            && !self.picker_open
            && !self.menu.as_ref().is_some_and(|m| m.open);
        if !in_search
            && no_overlay
            && let Some(sb) = search_bounds
        {
            candidates.push(search_target(origin, rect_tuple(sb)));
        }
        if let Some(i) = pick(origin, &candidates, direction) {
            let focus = rects.get(i).map_or(&search, |(_, _, focus)| focus);
            window.focus(focus, cx);
            cx.notify();
        }
    }

    /// The place of the widget with the keyboard focus on it or inside it.
    fn focused_widget(&self, window: &Window, cx: &App) -> Option<usize> {
        self.widgets.iter().position(|w| {
            ui::anchor_focus(&panel::widget_focus_id(w.kind()), window, cx)
                .is_some_and(|f| f.contains_focused(window, cx))
        })
    }

    /// Alt+Shift+Up / Alt+Shift+Down take the focused card to the next size (the keyboard
    /// alternative to dragging its edge).
    fn resize_widget_by_key(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.widgets_collapsed(cx) {
            return;
        }
        let Some(kind) = self.focused_widget(window, cx).map(|i| self.widgets[i].kind()) else { return };
        let Some(size) = shelf::neighbour(Store::of(cx).config.widget_surfaces(kind).size, by) else { return };
        // The control that has the focus may not be there at the new size.
        if let Some(focus) = ui::anchor_focus(&panel::widget_focus_id(kind), window, cx) {
            window.focus(&focus, cx);
        }
        edit(cx, |c| c.set_widget_panel_size(kind, size));
    }

    /// Alt+Up / Alt+Down move the focused widget (the keyboard alternative to dragging).
    fn move_widget_by_key(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let kinds: Vec<WidgetKind> = self.widgets.iter().map(|w| w.kind()).collect();
        let Some(index) = self.focused_widget(window, cx) else { return };
        let to = index as isize + delta;
        if to < 0 || to as usize >= kinds.len() {
            return;
        }
        self.move_widget_to(kinds[index], to as usize, cx);
    }

    /// Moves `kind` to `to` among the panel's widgets, which are not the whole config list.
    fn move_widget_to(&mut self, kind: WidgetKind, to: usize, cx: &mut Context<Self>) {
        let visible: Vec<WidgetKind> = self.widgets.iter().map(|w| w.kind()).collect();
        let all: Vec<WidgetKind> = Store::of(cx).config.widgets.iter().map(|w| w.kind()).collect();
        if let Some(index) = panel::config_index(&all, &visible, kind, to) {
            edit(cx, |c| c.move_widget(kind, index));
        }
    }

    /// Typing anywhere focuses the search with that character.
    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        if m.control || m.alt || m.platform || self.set.open.is_some() {
            return;
        }
        if self.menu.as_ref().is_some_and(|m| m.open) || self.picker_open {
            return;
        }
        if self.settings.open || self.settings.quick.open {
            return;
        }
        let Some(text) = event.keystroke.key_char.clone() else { return };
        if text.chars().count() != 1 || text.chars().any(char::is_control) {
            return;
        }
        let search = self.search.read(cx).focus_handle(cx);
        if search.is_focused(window) {
            return;
        }
        window.focus(&search, cx);
        self.search.update(cx, |s, cx| s.insert(text, window, cx));
        cx.stop_propagation();
    }

    // ---- Pointer ----------------------------------------------------------------------------------

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        part::touch(self);
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if self.pin_drag.is_some() {
            home::drag_pinned(self, event.position, cx);
        }
        if let Some(resize) = &mut self.widget_resize {
            resize.moved(event.position.y, Theme::of(cx).px(1.0));
            cx.notify();
            return;
        }
        if self.widget_drag.is_some() && !self.drag_widget_out(event.position, window, cx) {
            panel::drag_widget(self, event.position, cx);
        }
    }

    /// Pointer moves outside the window (the root only hears moves over it).
    fn pointer_outside(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        let p = event.position;
        if p.x < px(0.) || p.y < px(0.) || p.x >= viewport.width || p.y >= viewport.height {
            self.on_mouse_move(event, window, cx);
        }
    }

    /// A widget dragged past the hub's edge leaves the panel: a live ghost of its card follows the
    /// pointer on the desktop until it is dropped there or brought back. True while outside.
    fn drag_widget_out(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.widget_drag.as_ref().filter(|d| d.active) else { return false };
        let Some(kind) = self.widgets.iter().map(|w| w.kind()).find(|k| panel::kind_key(*k) == drag.key) else {
            return false;
        };
        // Already on the desktop: stay inside panel reorder so dragging never hijacks that window.
        if Store::of(cx).config.widget_on_desktop(kind) {
            return false;
        }
        let Some(desktop) = Desktop::get(cx) else { return false };
        let viewport = window.viewport_size();
        let margin = Theme::of(cx).px(DETACH_MARGIN);
        let outside = widget_outside(position, viewport, margin, self.widget_out);
        if !outside {
            if std::mem::take(&mut self.widget_out) {
                desktop.update(cx, |d, cx| d.drag_back(kind, cx));
                cx.notify();
            }
            return false;
        }
        let Some(cursor) = platform::cursor_pos() else { return true };
        let scale = f64::from(self.surface.scale());
        let grab = (phys(f64::from(f32::from(drag.grab.x)), scale), phys(f64::from(f32::from(drag.grab.y)), scale));
        if !std::mem::replace(&mut self.widget_out, true) {
            cx.notify();
        }
        desktop.update(cx, |d, cx| d.drag_out(kind, (cursor.0 - grab.0, cursor.1 - grab.1), cx));
        true
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        home::release_pinned(self, cx);
        if let Some(drag) = self.pin_drag.take()
            && drag.active
        {
            self.swallow_click = true;
            let to = drag.index();
            if to != drag.from {
                edit(cx, |c| c.move_pinned(&drag.key, to));
            }
            cx.notify();
        }
        if let Some(resize) = self.widget_resize.take() {
            self.swallow_click = true;
            edit(cx, |c| c.set_widget_panel_size(resize.kind, resize.size));
            cx.notify();
        }
        panel::release_card(self, cx);
        if let Some(drag) = self.widget_drag.take()
            && drag.active
        {
            self.swallow_click = true;
            let to = drag.index();
            let kind = self.widgets.iter().map(|w| w.kind()).find(|k| panel::kind_key(*k) == drag.key);
            let desktop = Desktop::get(cx);
            if std::mem::take(&mut self.widget_out) {
                if let (Some(kind), Some(desktop)) = (kind, desktop) {
                    desktop.update(cx, |d, cx| d.drop_ghost(kind, cx));
                }
            } else {
                if let Some(desktop) = desktop {
                    desktop.update(cx, |d, cx| d.cancel_ghost(cx));
                }
                if let Some(kind) = kind
                    && to != drag.from
                {
                    self.move_widget_to(kind, to, cx);
                }
            }
            cx.notify();
        }
        // The click that ends a drag arrives first; the next press starts clean.
        let view = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = view.update(cx, |hub, _| hub.swallow_click = false);
        });
    }
}

/// A deferred hub command (menu entries).
type HubAction = Box<dyn Fn(&mut Hub, &mut Window, &mut Context<Hub>)>;

/// The Running sets widget is shown in the hub panel.
fn panel_shows_running_sets(config: &Config) -> bool {
    config.widget_in_panel(WidgetKind::RunningSets)
}

/// Whether the kind has a page under Settings › Widgets.
pub(crate) fn has_settings(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::Media
            | WidgetKind::Subscriptions
            | WidgetKind::AgentUsage
            | WidgetKind::Discord
            | WidgetKind::OpenApps
            | WidgetKind::Focus
            | WidgetKind::GameReminders
            | WidgetKind::ZunoActions
            | WidgetKind::Agents
            | WidgetKind::Github
    ) && crate::widgets::available(kind)
}

/// Edits the config and tells every surface (see [`Store::edit`]).
pub(crate) fn edit<R>(cx: &mut App, f: impl FnOnce(&mut Config) -> R) -> R {
    let (result, changes) = cx.update_global(|store: &mut Store, _| store.edit(f));
    cx.global::<Inputs>().send(Input::StoreEdited(changes));
    result
}

/// Element id of the Pinned tile with `key` (an item id or `set:<id>`).
fn tile_id(key: &str) -> gpui::ElementId {
    gpui::ElementId::Name(SharedString::from(format!("pin:{key}")))
}

fn rect_tuple(b: Bounds<Pixels>) -> (f32, f32, f32, f32) {
    (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height))
}

/// Compare against the nearest point along the wide search field, so Down from any
/// aligned column reaches it and Left from the first footer action returns to it.
fn search_target(from: (f32, f32, f32, f32), search: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (x, y, width, height) = search;
    ((from.0 + from.2 / 2.0).clamp(x, x + width), y, 0.0, height)
}

/// The nearest rect in `direction` (unit x, y) from `from` (`x, y, w, h` each): distance along
/// the direction plus twice the sideways offset, centres compared (`nav.ts`).
fn pick(from: (f32, f32, f32, f32), candidates: &[(f32, f32, f32, f32)], direction: (f32, f32)) -> Option<usize> {
    let centre = |r: &(f32, f32, f32, f32)| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let (fx, fy) = centre(&from);
    candidates
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let (cx, cy) = centre(r);
            let (dx, dy) = (cx - fx, cy - fy);
            let along = dx * direction.0 + dy * direction.1;
            let side = (dx * direction.1 - dy * direction.0).abs();
            (along > 1.0).then_some((i, along + 2.0 * side))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

impl Render for Hub {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.set_global(NavTargets::default());
        let theme = Theme::of(cx).clone();
        let tokens = theme.tokens();
        let c = &tokens.colors;
        let s = |v: f32| theme.px(v);

        let collapsed = self.widgets_collapsed(cx);
        let view = cx.entity().downgrade();
        let close = move |window: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |hub, cx| hub.hide(window, cx));
        };
        let hwnd = self.hwnd;
        // Deferred: restoring resizes the window, which must not happen inside an input handler.
        let restore = move |window: &mut Window, cx: &mut App| {
            window.spawn(cx, async move |_| platform::restore(hwnd)).detach();
        };
        let titlebar = TitleBar::new("hub-titlebar", t(cx, "main.title"), close).on_restore(restore);

        // Settings slides in from the right over the hub, which drifts left and fades out.
        let settings_open = self.settings.open;
        let slide = if settings_open {
            Transition::enter(cx)
        } else {
            Transition::token(cx, DurationToken::Fast, EasingToken::Exit)
        };
        let shown =
            zuno_ui::motion::animate("hub-settings-layer", f32::from(u8::from(settings_open)), slide, window, cx);
        let covered = settings_open && (shown - 1.0).abs() < 0.001;
        let settings_layer = (settings_open || shown > 0.001).then(|| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w_full()
                .left(s(24.0 * (1.0 - shown)))
                .opacity(shown.clamp(0.0, 1.0))
                .child(settings::render(self, window, cx))
        });

        let home_layer = (!covered).then(|| {
            let left =
                part::Part::element(&self.left.clone(), StyleRefinement::default().size_full(), home::render, cx);
            let panel_width = if collapsed { RAIL_WIDTH } else { PANEL_WIDTH };
            let panel = panel::render(self, collapsed, window, cx);
            let held_left = self.motion.held_left;
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w_full()
                .left(s(-24.0 * shown))
                .opacity((1.0 - shown).clamp(0.0, 1.0))
                .flex()
                .child(match held_left {
                    Some(width) => div().flex_none().w(px(width)).h_full().child(left),
                    None => div().flex_1().min_w_0().h_full().child(left),
                })
                .child(div().flex_none().w(px(1.)).h_full().bg(hsla(c.stroke)))
                .child(match held_left {
                    // While the window changes width the slot fills what is left, so the panel is
                    // revealed or covered by the moving edge instead of reflowing.
                    Some(_) => div().flex_1().min_w_0().h_full().overflow_hidden().bg(hsla(c.panel)).child(panel),
                    None => div().flex_none().w(s(panel_width)).h_full().bg(hsla(c.panel)).child(panel),
                })
        });
        let workspace =
            div().relative().flex_1().min_h_0().overflow_hidden().children(home_layer).children(settings_layer);

        if let Some(menu) = self.menu.as_mut().filter(|m| m.open && m.return_to.is_none()) {
            menu.return_to = window.focused(cx);
        }
        let menu = self.menu.clone().map(|menu| {
            let entries = self.menu_entries(&menu.spec, cx);
            let view = cx.entity().downgrade();
            ContextMenu::new("hub-menu", menu.open, menu.at, entries, move |window, cx| {
                let _ = view.update(cx, |hub, cx| hub.close_menu(window, cx));
            })
            .into_any_element()
        });
        let overlay = set_overlay::render(self, window, cx);
        let deletion = set_overlay::deletion(self, window, cx);
        let quick = settings::render_quick(self, window, cx);
        let settings_overlays = settings::overlays(self, window, cx);

        let ornament_opacity =
            if self.searching() || self.page == Page::AllApps { 0.4 } else { 1.0 - 0.6 * shown.clamp(0.0, 1.0) };
        let decoration =
            self.settings.decoration_draft.as_ref().or(Store::of(cx).config.appearance.decoration.as_ref()).cloned();
        let decoration = if decoration.is_some() {
            let safe = self.decoration_safe_area(window, cx);
            let reference = self.decoration_reference(window, safe, cx);
            self.decoration_art.render(decoration.as_ref(), ornament_opacity, safe, reference, window, cx)
        } else {
            self.decoration_art.render(None, ornament_opacity, Bounds::default(), size(px(0.0), px(0.0)), window, cx)
        };
        let ornament_opacity = if decoration.is_some() { ornament_opacity * 0.2 } else { ornament_opacity };
        let stage = div().relative().size_full().flex().flex_col().child(titlebar).child(workspace);
        div()
            .id("hub-root")
            .key_context(CONTEXT)
            .track_focus(&self.root_focus)
            .size_full()
            .relative()
            .overflow_hidden()
            .font_family(theme.font_family())
            .text_size(theme.text_size(TextSize::Body))
            .text_color(hsla(c.text_primary))
            // No edge or corner radius of its own: DWM clips the window to the Windows corners.
            .when_some(self.backing.paint(tokens), |el, backdrop| el.bg(theme.gradient(backdrop)))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(|hub, _: &ShowContextMenu, window, cx| {
                if hub.root_focus.is_focused(window)
                    && !hub.settings.open
                    && !hub.searching()
                    && hub.set.open.is_none()
                    && hub.set.deleting.is_none()
                    && !hub.picker_open
                    && !hub.settings.quick.open
                    && let Some(bounds) = ui::anchor_bounds(&"hub-left".into(), window, cx)
                {
                    let inset = Theme::of(cx).px(16.0);
                    hub.open_menu(bounds.origin + point(inset, inset), MenuSpec::Grid, cx);
                }
            }))
            .on_action(cx.listener(|hub, _: &NavUp, window, cx| hub.navigate((0.0, -1.0), window, cx)))
            .on_action(cx.listener(|hub, _: &NavDown, window, cx| hub.navigate((0.0, 1.0), window, cx)))
            .on_action(cx.listener(|hub, _: &NavLeft, window, cx| hub.navigate((-1.0, 0.0), window, cx)))
            .on_action(cx.listener(|hub, _: &NavRight, window, cx| hub.navigate((1.0, 0.0), window, cx)))
            .on_action(cx.listener(|hub, _: &MoveWidgetUp, window, cx| hub.move_widget_by_key(-1, window, cx)))
            .on_action(cx.listener(|hub, _: &MoveWidgetDown, window, cx| hub.move_widget_by_key(1, window, cx)))
            .on_action(cx.listener(|hub, _: &ShrinkWidget, window, cx| hub.resize_widget_by_key(-1, window, cx)))
            .on_action(cx.listener(|hub, _: &GrowWidget, window, cx| hub.resize_widget_by_key(1, window, cx)))
            .capture_key_down(cx.listener(|hub, _, _, _| part::touch(hub)))
            .capture_any_mouse_down(cx.listener(|hub, _, _, _| part::touch(hub)))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .children(self.backing.grain(tokens).map(material::grain))
            .child(zuno_ui::surface::window_decoration_with_opacity(&theme, ornament_opacity))
            .children(decoration)
            .child(stage)
            // A widget dragged out of the window is still followed (see `drag_widget_out`), like the
            // edge of a card.
            .when(self.widget_drag.is_some() || self.widget_resize.is_some(), |el| {
                el.child(ui::window_pointer(cx.entity().downgrade(), Self::pointer_outside, None))
            })
            .children(overlay)
            .children(deletion)
            .children(settings_overlays)
            .children(quick)
            .children(menu)
    }
}

/// Whether a dragged widget is outside the hub: requires crossing `margin` beyond the viewport
/// to detach, and re-entering the viewport to return.
fn widget_outside(position: Point<Pixels>, viewport: gpui::Size<Pixels>, margin: Pixels, was_out: bool) -> bool {
    let m = if was_out { px(0.) } else { margin };
    position.x < -m || position.y < -m || position.x >= viewport.width + m || position.y >= viewport.height + m
}

#[cfg(test)]
mod tests {
    use zuno_shell::gpui::{point, px, size};

    use super::{pick, search_target, widget_outside};

    #[test]
    fn widget_detach_requires_crossing_the_dead_zone_and_reattaches_inside() {
        let viewport = size(px(800.0), px(600.0));
        let margin = px(28.0);
        // Inside viewport or within the 28 px dead-zone outside does not detach.
        assert!(!widget_outside(point(px(799.0), px(300.0)), viewport, margin, false));
        assert!(!widget_outside(point(px(805.0), px(300.0)), viewport, margin, false));
        assert!(!widget_outside(point(px(827.0), px(300.0)), viewport, margin, false));
        assert!(!widget_outside(point(px(-27.0), px(300.0)), viewport, margin, false));
        // Crossing past the dead-zone detaches.
        assert!(widget_outside(point(px(828.0), px(300.0)), viewport, margin, false));
        assert!(widget_outside(point(px(-29.0), px(300.0)), viewport, margin, false));
        // Once detached, stays outside until re-entering the viewport itself.
        assert!(widget_outside(point(px(805.0), px(300.0)), viewport, margin, true));
        assert!(!widget_outside(point(px(799.0), px(300.0)), viewport, margin, true));
    }

    #[test]
    fn pick_prefers_the_aligned_neighbour() {
        let from = (0.0, 0.0, 100.0, 80.0);
        let cells = [(110.0, 0.0, 100.0, 80.0), (0.0, 90.0, 100.0, 80.0), (110.0, 90.0, 100.0, 80.0)];
        assert_eq!(pick(from, &cells, (1.0, 0.0)), Some(0));
        assert_eq!(pick(from, &cells, (0.0, 1.0)), Some(1));
        assert_eq!(pick(from, &cells, (-1.0, 0.0)), None);
        assert_eq!(pick(from, &cells, (0.0, -1.0)), None);
    }

    #[test]
    fn pick_between_footer_and_grid() {
        let search = (16.0, 428.0, 396.0, 34.0);
        let recent = (416.0, 428.0, 34.0, 34.0);
        let tile = (276.0, 316.0, 126.0, 84.0);
        let above = (276.0, 228.0, 126.0, 84.0);
        assert_eq!(pick(tile, &[recent, search_target(tile, search)], (0.0, 1.0)), Some(1));
        assert_eq!(pick(above, &[tile, search_target(above, search)], (0.0, 1.0)), Some(0));
        assert_eq!(pick(recent, &[tile, search_target(recent, search)], (-1.0, 0.0)), Some(1));
        assert_eq!(pick(search, &[above, tile, recent], (0.0, -1.0)), Some(1));
    }
}
