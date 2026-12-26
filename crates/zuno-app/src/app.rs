//! The running app: one UI-thread loop that receives everything coming from outside GPUI (shell
//! service, native notch, WinEvents, media session, file changes, set launches) and hands it to
//! the surface modules: the dock, the hub (which holds Settings) and the desktop widgets.

use std::time::Duration;

use zuno_core::{
    dock::{media::MediaInfo, notch::NotchEvent, winevents::WinEvent},
    placement::session::{Progress, Report},
    widgets::{WidgetKind, zuno_actions},
};
use zuno_shell::{
    InstanceGuard, ShellEvent, ShellService, TrayIcon, TrayItem, TrayOptions,
    gpui::{App, AppContext as _, AsyncApp, BorrowAppContext as _, Context, Entity, Global, Window, WindowHandle},
};
use zuno_ui::{I18n, Theme, i18n::t};

use crate::{
    catalog,
    dock::{self, Dock, DockTheme},
    hotkeys::{HOTKEY_DOCK, HOTKEY_MAIN, HotkeyCommand, Hotkeys},
    hub::{self, Hub},
    state::{Changes, Store},
    watch,
    widgets::{self, Desktop, kinds::media},
};

/// `zuno.exe --quit` asks a running Zuno to quit as from its tray (the installer uses it).
pub const QUIT_ARG: &str = "--quit";

const MENU_DOCK: u32 = 1;
const MENU_QUIT: u32 = 2;
const MENU_HUB: u32 = 3;

/// A burst of file events (an atomic save is several) is read once after this quiet time.
const FILES_SETTLE: Duration = Duration::from_millis(150);
#[cfg(debug_assertions)]
const DEV_RESOURCES_SETTLE: Duration = Duration::from_millis(200);

pub enum Input {
    Shell(ShellEvent),
    Notch(NotchEvent),
    Win(WinEvent),
    #[cfg_attr(not(feature = "media"), allow(dead_code))]
    Media(Option<MediaInfo>),
    FilesChanged,
    /// Debug-only: a theme or locale JSON changed under `resources/`.
    #[cfg(debug_assertions)]
    DevResourcesChanged,
    /// A catalog watcher saw apps installed, updated or removed.
    CatalogChanged,
    /// A catalog scan started or finished.
    CatalogBusy,
    /// A surface edited the config or Recent: the others follow.
    StoreEdited(Changes),
    /// Open, close or toggle the hub (dock buttons).
    Hub(HubRequest),
    /// The Focus timer or its scene changed: the surfaces that show it redraw.
    #[cfg(feature = "focus")]
    Focus,
    /// Settings records or changes a global shortcut.
    Hotkey(HotkeyCommand),
    /// A Zuno actions key was pressed or edited.
    #[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
    ZunoActions(zuno_actions::Command),
    /// The look for a new Zuno moved on, or it is time to see if it can be installed.
    Update,
    /// The user asked to install the new Zuno.
    InstallUpdate,
    /// Progress of `Hub::launch_set`.
    SetProgress(String, Progress),
    SetDone(String, Vec<Report>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum HubRequest {
    /// Hide a shown hub, show a hidden or minimized one (the dock's Open button, the hotkey).
    Toggle,
    Show,
    /// Show the hub with a set open (a desktop Running sets widget).
    OpenSet(String),
    /// Open every app of a set (a Running sets menu); the hub stays as it is.
    LaunchSet(String),
    /// Show Settings › Widgets › Subscriptions on a subscription (by id), or on a new one.
    EditSubscription(Option<String>),
    /// Show Settings › Widgets on this kind's page (a desktop widget's menu).
    WidgetSettings(WidgetKind),
    /// Show the hub on the Game reminders settings, on a `(game, reminder)` when one is named.
    #[cfg_attr(not(feature = "game-reminders"), allow(dead_code))]
    GameReminders(Option<(String, String)>),
}

/// Where the outside world sends [`Input`]s.
#[derive(Clone)]
pub struct Inputs(pub async_channel::Sender<Input>);

impl Global for Inputs {}

impl Inputs {
    pub fn send(&self, input: Input) {
        let _ = self.0.try_send(input);
    }
}

/// The surfaces. Each one is optional so a module can fail (or be disabled) without the others.
#[derive(Default)]
pub struct Modules {
    pub dock: Option<WindowHandle<Dock>>,
    pub hub: Option<WindowHandle<Hub>>,
    pub desktop: Option<Entity<Desktop>>,
}

impl Modules {
    pub(crate) fn dock(&self, cx: &mut App, f: impl FnOnce(&mut Dock, &mut Window, &mut Context<Dock>)) {
        if let Some(dock) = &self.dock {
            let _ = dock.update(cx, f);
        }
    }

    pub(crate) fn hub(&self, cx: &mut App, f: impl FnOnce(&mut Hub, &mut Window, &mut Context<Hub>)) {
        if let Some(hub) = &self.hub {
            let _ = hub.update(cx, f);
        }
    }

    fn hub_shown(&self, cx: &mut App) -> bool {
        let mut shown = false;
        self.hub(cx, |h, _, _| shown = h.is_shown());
        shown
    }

    pub(crate) fn desktop(&self, cx: &mut App, f: impl FnOnce(&mut Desktop, &mut Context<Desktop>)) {
        if let Some(desktop) = &self.desktop {
            desktop.update(cx, f);
        }
    }
}

pub fn tray_options(cx: &App) -> TrayOptions {
    TrayOptions {
        tooltip: t(cx, "tray.tooltip").to_string(),
        icon: TrayIcon::Application,
        menu: vec![
            TrayItem::Action { id: MENU_HUB, label: t(cx, "tray.show").to_string() },
            TrayItem::Action { id: MENU_DOCK, label: t(cx, "tray.showDock").to_string() },
            TrayItem::Separator,
            TrayItem::Action { id: MENU_QUIT, label: t(cx, "tray.quit").to_string() },
        ],
    }
}

/// Starts the modules and runs the input loop until Quit.
pub fn run(
    cx: &mut App,
    guard: InstanceGuard,
    service: ShellService,
    shell_events: async_channel::Receiver<ShellEvent>,
) {
    let (tx, rx) = async_channel::unbounded();
    cx.set_global(Inputs(tx.clone()));
    forward(cx, shell_events, tx.clone(), Input::Shell);
    let (files_tx, files_rx) = async_channel::unbounded();
    for dir in Store::of(cx).watched_dirs() {
        watch::directory(dir, files_tx.clone());
    }
    forward(cx, files_rx, tx.clone(), |()| Input::FilesChanged);
    #[cfg(debug_assertions)]
    if let Some(dev_dir) = zuno_core::dev_resources_dir() {
        let (dev_tx, dev_rx) = async_channel::unbounded();
        let mut watching = false;
        for sub in ["themes", "locales"] {
            let dir = dev_dir.join(sub);
            if dir.is_dir() {
                watch::directory(dir, dev_tx.clone());
                watching = true;
            }
        }
        if watching {
            forward(cx, dev_rx, tx.clone(), |()| Input::DevResourcesChanged);
        }
    }
    // Before the windows: what the widgets read arrives while those are being made.
    sync_feeds(cx);
    let dock_task = dock::open(cx);
    let hub_task = hub::open(cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let mut modules = Modules::default();
        match dock_task.await {
            Ok(dock) => {
                let _ = dock.update(cx, |d, window, cx| d.start(window, cx));
                modules.dock = Some(dock);
            }
            Err(e) => eprintln!("dock not opened: {e:?}"),
        }
        match hub_task.await {
            Ok(hub) => modules.hub = Some(hub),
            Err(e) => eprintln!("hub not opened: {e:?}"),
        }
        modules.desktop = Some(cx.update(Desktop::start));
        cx.update(|cx| {
            sync_alerts(cx);
            catalog::start(cx);
            if Store::of(cx).first_run {
                // Saved once, so the hub opens by itself only on the very first start.
                cx.update_global(|store: &mut Store, _| store.edit(|_| ()));
                modules.hub(cx, |h, w, cx| h.show(w, cx));
            }
            if crate::update::start(cx) {
                modules.hub(cx, |h, w, cx| h.show(w, cx));
            }
        });
        let mut hotkeys = cx.update(|cx| Hotkeys::start(&service, cx));
        let mut service = Some(service);
        // An input taken while draining a burst of file changes, handled next.
        let mut held: Option<Input> = None;
        loop {
            let input = match held.take() {
                Some(input) => input,
                None => match rx.recv().await {
                    Ok(input) => input,
                    Err(_) => break,
                },
            };
            if let Input::FilesChanged = input {
                // Let the writer finish, then read once for the whole burst.
                cx.background_executor().timer(FILES_SETTLE).await;
                while let Ok(next) = rx.try_recv() {
                    if !matches!(next, Input::FilesChanged) {
                        held = Some(next);
                        break;
                    }
                }
            }
            #[cfg(debug_assertions)]
            if let Input::DevResourcesChanged = input {
                cx.background_executor().timer(DEV_RESOURCES_SETTLE).await;
                while let Ok(next) = rx.try_recv() {
                    if !matches!(next, Input::DevResourcesChanged) {
                        held = Some(next);
                        break;
                    }
                }
            }
            let quit = cx.update(|cx| {
                let quit = handle(&modules, &service, &mut hotkeys, input, cx);
                if let Some(service) = &service {
                    hotkeys.sync_keys(service, cx);
                }
                quit
            });
            if quit {
                // Gives media apps their volume back.
                #[cfg(feature = "focus")]
                cx.update(crate::widgets::kinds::focus::shutdown);
                cx.update(|cx| modules.hub(cx, |h, w, cx| h.before_exit(w, cx)));
                // Removes the tray icon and the hotkeys before the process ends.
                service.take();
                cx.update(|cx| cx.quit());
                break;
            }
        }
        drop(guard);
    })
    .detach();
}

fn forward<T: Send + 'static>(
    cx: &App,
    rx: async_channel::Receiver<T>,
    tx: async_channel::Sender<Input>,
    wrap: impl Fn(T) -> Input + Send + 'static,
) {
    cx.background_spawn(async move {
        while let Ok(event) = rx.recv().await {
            if tx.send(wrap(event)).await.is_err() {
                break;
            }
        }
    })
    .detach();
}

/// Returns true to quit.
fn handle(
    modules: &Modules,
    service: &Option<ShellService>,
    hotkeys: &mut Hotkeys,
    input: Input,
    cx: &mut App,
) -> bool {
    match input {
        Input::Hotkey(command) => {
            if let Some(service) = service
                && let Some((kind, result)) = hotkeys.run(command, service, cx)
            {
                modules.hub(cx, |h, w, cx| h.hotkey_result(kind, result, w, cx));
            }
        }
        Input::Shell(ShellEvent::Hotkey(HOTKEY_DOCK)) => modules.dock(cx, |d, w, cx| d.toggle_from_hotkey(w, cx)),
        Input::Shell(ShellEvent::Hotkey(HOTKEY_MAIN)) | Input::Hub(HubRequest::Toggle) => {
            modules.hub(cx, |h, w, cx| h.toggle(w, cx))
        }
        Input::Shell(ShellEvent::SecondInstance(args)) if args.iter().any(|a| a == QUIT_ARG) => return true,
        Input::Shell(ShellEvent::TrayActivated | ShellEvent::TrayMenu(MENU_HUB) | ShellEvent::SecondInstance(_))
        | Input::Hub(HubRequest::Show) => modules.hub(cx, |h, w, cx| h.show(w, cx)),
        Input::Hub(HubRequest::OpenSet(set_id)) => modules.hub(cx, |h, w, cx| h.show_set(&set_id, w, cx)),
        Input::Hub(HubRequest::LaunchSet(set_id)) => modules.hub(cx, |h, _, cx| h.launch_set(&set_id, cx)),
        Input::Hub(HubRequest::EditSubscription(entry)) => {
            modules.hub(cx, |h, w, cx| h.show_subscription(entry, w, cx))
        }
        Input::Hub(HubRequest::WidgetSettings(kind)) => modules.hub(cx, |h, w, cx| h.show_widget_settings(kind, w, cx)),
        #[cfg(feature = "focus")]
        Input::Focus => {
            modules.hub(cx, |h, _, cx| h.focus_changed(cx));
            modules.desktop(cx, |d, cx| d.focus_changed(cx));
            modules.dock(cx, |d, w, cx| d.focus_changed(w, cx));
        }
        #[cfg(feature = "game-reminders")]
        Input::Hub(HubRequest::GameReminders(target)) => {
            modules.hub(cx, |h, w, cx| h.show_game_reminders(target, w, cx))
        }
        #[cfg(not(feature = "game-reminders"))]
        Input::Hub(HubRequest::GameReminders(_)) => {}
        Input::Shell(ShellEvent::TrayMenu(MENU_DOCK)) => modules.dock(cx, |d, w, cx| d.reveal_sticky(w, cx)),
        Input::Shell(ShellEvent::TrayMenu(MENU_QUIT)) => return true,
        Input::Shell(ShellEvent::Hotkey(id)) => {
            if let Some(key) = hotkeys.key(id) {
                widgets::kinds::zuno_actions::handle(modules, zuno_actions::Command::Run(key), cx);
            }
        }
        Input::Shell(_) => {}
        Input::ZunoActions(zuno_actions::Command::Probe(accelerator)) => {
            if let Some(service) = service {
                let free = hotkeys.probe(&accelerator, service);
                modules.hub(cx, |h, _, cx| h.action_hotkey_probed(&accelerator, free, cx));
            }
        }
        Input::ZunoActions(command) => widgets::kinds::zuno_actions::handle(modules, command, cx),
        Input::Notch(event) => match event {
            NotchEvent::ColorModeChanged => {
                if !apply_themes(modules, cx).0 {
                    // GPUI's WM_SETTINGCHANGE resets DWMWA_USE_IMMERSIVE_DARK_MODE to the system
                    // mode even when a fixed theme stays unchanged; restore the hub's DWM state.
                    modules.hub(cx, |h, w, cx| h.apply_material(w, cx));
                }
            }
            NotchEvent::AnimationSettingChanged => {
                apply_themes(modules, cx);
            }
            NotchEvent::DisplayChanged => {
                modules.desktop(cx, |d, cx| d.displays_changed(cx));
                modules.dock(cx, |d, w, cx| d.on_notch(event, w, cx));
            }
            event => modules.dock(cx, |d, w, cx| d.on_notch(event, w, cx)),
        },
        Input::Win(event) => {
            modules.dock(cx, |d, w, cx| d.on_win_event(event, w, cx));
            modules.hub(cx, |h, w, cx| h.on_win_event(event, w, cx));
            modules.desktop(cx, |d, cx| d.on_win_event(event, cx));
        }
        Input::Media(info) => {
            modules.hub(cx, |h, w, cx| h.set_media(info.clone(), w, cx));
            modules.desktop(cx, |d, cx| d.set_media(info.clone(), cx));
            modules.dock(cx, |d, w, cx| d.set_media(info, w, cx));
        }
        Input::FilesChanged => {
            let changes = cx.update_global(|store: &mut Store, _| store.reload());
            apply(modules, service, changes, cx);
        }
        #[cfg(debug_assertions)]
        Input::DevResourcesChanged => reload_dev_resources(modules, service, cx),
        Input::StoreEdited(changes) => apply(modules, service, changes, cx),
        Input::CatalogChanged => catalog::changed(cx),
        Input::CatalogBusy => modules.hub(cx, |h, w, cx| h.catalog_busy_changed(w, cx)),
        Input::Update => {
            modules.hub(cx, |h, _, cx| h.update_changed(cx));
            crate::update::settle(modules.hub_shown(cx), cx);
        }
        Input::InstallUpdate => crate::update::install(modules.hub_shown(cx), cx),
        Input::SetProgress(set_id, progress) => modules.hub(cx, |h, w, cx| h.on_set_progress(&set_id, progress, w, cx)),
        Input::SetDone(set_id, reports) => modules.hub(cx, |h, w, cx| h.on_set_done(&set_id, &reports, w, cx)),
    }
    false
}

fn apply(modules: &Modules, service: &Option<ShellService>, changes: Changes, cx: &mut App) {
    if changes == Changes::default() {
        return;
    }
    if changes.config {
        let language = Store::of(cx).language();
        if I18n::of(cx).language() != language {
            I18n::set_language(language, cx);
            if let Some(service) = service {
                service.set_tray(Some(tray_options(cx)));
            }
        }
    }
    if changes.themes {
        apply_themes(modules, cx);
    }
    if changes.config {
        sync_widget_services(cx);
    }
    modules.dock(cx, |d, w, cx| d.store_changed(changes, w, cx));
    modules.hub(cx, |h, w, cx| h.store_changed(changes, w, cx));
    if changes.config || changes.catalog {
        modules.desktop(cx, |d, cx| d.sync(cx));
    }
}

/// Syncs every widget background service with the current config. Services stop completely when
/// their widget has no active surface (`!config.widget_active(kind)`).
fn sync_widget_services(cx: &mut App) {
    sync_feeds(cx);
    sync_alerts(cx);
}

/// What the widgets show.
fn sync_feeds(cx: &mut App) {
    media::sync_source(cx);
    crate::widgets::kinds::subscriptions::rates::sync(cx);
    #[cfg(feature = "focus")]
    crate::widgets::kinds::focus::sync(cx);
    #[cfg(feature = "open-apps")]
    crate::widgets::kinds::open_apps::sync(cx);
    #[cfg(feature = "agents")]
    crate::widgets::kinds::agents::feed::sync(cx);
    #[cfg(feature = "agent-usage")]
    crate::widgets::kinds::agent_usage::feed::sync(cx);
    #[cfg(feature = "discord")]
    crate::widgets::kinds::discord::feed::sync(cx);
    #[cfg(feature = "github")]
    crate::widgets::kinds::github::feed::sync(cx);
}

/// The notifications of the widgets that remind.
fn sync_alerts(cx: &mut App) {
    #[cfg(feature = "game-reminders")]
    crate::widgets::kinds::game_reminders::alerts::sync(cx);
    crate::widgets::kinds::subscriptions::alerts::sync(cx);
}

/// Re-resolves both themes (theme, personalization, Windows light/dark mode and animation
/// setting) and redraws. Returns `(hub_changed, dock_changed)`.
fn apply_themes(modules: &Modules, cx: &mut App) -> (bool, bool) {
    let themes = Store::of(cx).themes();
    let hub_changed = Theme::of(cx).tokens() != &themes.window;
    if hub_changed {
        Theme::set(themes.window, cx);
    }
    if Theme::widget(cx).tokens() != &themes.widget {
        Theme::set_widget(themes.widget, cx);
        cx.refresh_windows();
    }
    let dock_changed = DockTheme::of(cx).tokens() != &themes.dock;
    if dock_changed {
        DockTheme::set(themes.dock, cx);
        modules.dock(cx, |d, w, cx| d.theme_changed(w, cx));
    }
    if hub_changed || dock_changed {
        modules.hub(cx, |h, w, cx| h.theme_changed(w, cx));
    }
    (hub_changed, dock_changed)
}

#[cfg(debug_assertions)]
fn reload_dev_resources(modules: &Modules, service: &Option<ShellService>, cx: &mut App) {
    let (hub_theme, dock_theme) = apply_themes(modules, cx);
    let theme_changed = hub_theme || dock_theme;
    let locale_changed = I18n::reload(cx);
    if locale_changed {
        if let Some(service) = service {
            service.set_tray(Some(tray_options(cx)));
        }
        modules.hub(cx, |h, w, cx| h.locale_changed(w, cx));
        modules.dock(cx, |d, _, cx| d.locale_changed(cx));
    }
    if !theme_changed && !locale_changed {
        // Edits to an inactive built-in palette still affect Personalization swatches.
        cx.refresh_windows();
    }
}
