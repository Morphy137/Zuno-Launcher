//! The running app: one UI-thread loop that receives everything coming from outside GPUI (shell
//! service, native notch, WinEvents, media session, file changes) and hands it to the surface
//! modules. Today that is the dock; the hub (phase 5), desktop widgets (phase 6) and settings
//! (phase 7) plug in next to it in [`Modules`] and get the same inputs.

use std::time::Duration;

use zuno_core::dock::{media::MediaInfo, notch::NotchEvent, winevents::WinEvent};
use zuno_shell::{
    Accelerator, InstanceGuard, ShellEvent, ShellService, TrayIcon, TrayItem, TrayOptions,
    gpui::{App, AppContext as _, AsyncApp, BorrowAppContext as _, Context, Global, Window, WindowHandle},
};
use zuno_ui::{I18n, Theme, i18n::t};

use crate::{
    dock::{self, Dock, DockTheme},
    state::{Changes, Store},
    watch,
};

/// Global hotkey ids.
pub const HOTKEY_DOCK: u32 = 1;
/// Side by side with the Tauri build, which owns `dock.hotkey` (Ctrl+Alt+D by default) until
/// phase 8 removes it.
pub const SIDE_BY_SIDE_DOCK_HOTKEY: &str = "ctrl+alt+g";

const MENU_DOCK: u32 = 1;
const MENU_QUIT: u32 = 2;

/// A burst of file events (an atomic save is several) is read once after this quiet time.
const FILES_SETTLE: Duration = Duration::from_millis(150);

pub enum Input {
    Shell(ShellEvent),
    Notch(NotchEvent),
    Win(WinEvent),
    Media(Option<MediaInfo>),
    FilesChanged,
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
}

impl Modules {
    fn dock(&self, cx: &mut App, f: impl FnOnce(&mut Dock, &mut Window, &mut Context<Dock>)) {
        if let Some(dock) = &self.dock {
            let _ = dock.update(cx, f);
        }
    }
}

pub fn tray_options(cx: &App) -> TrayOptions {
    TrayOptions {
        tooltip: t(cx, "tray.preview").to_string(),
        icon: TrayIcon::Application,
        menu: vec![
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
    let media_tx = tx.clone();
    zuno_core::dock::media::start(move |info| {
        let _ = media_tx.try_send(Input::Media(info));
    });
    match SIDE_BY_SIDE_DOCK_HOTKEY.parse::<Accelerator>() {
        Ok(accelerator) => {
            if let Err(e) = service.register_hotkey(HOTKEY_DOCK, accelerator) {
                eprintln!("dock hotkey {SIDE_BY_SIDE_DOCK_HOTKEY}: {e}");
            }
        }
        Err(e) => eprintln!("dock hotkey {SIDE_BY_SIDE_DOCK_HOTKEY}: {e:?}"),
    }
    let dock_task = dock::open(cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let mut modules = Modules::default();
        match dock_task.await {
            Ok(dock) => {
                let _ = dock.update(cx, |d, window, cx| d.start(window, cx));
                modules.dock = Some(dock);
            }
            Err(e) => eprintln!("dock not opened: {e:?}"),
        }
        let mut service = Some(service);
        while let Ok(input) = rx.recv().await {
            if let Input::FilesChanged = input {
                // Let the writer finish, then read once for the whole burst.
                cx.background_executor().timer(FILES_SETTLE).await;
                while let Ok(Input::FilesChanged) = rx.try_recv() {}
            }
            let quit = cx.update(|cx| handle(&modules, &service, input, cx));
            if quit {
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
fn handle(modules: &Modules, service: &Option<ShellService>, input: Input, cx: &mut App) -> bool {
    match input {
        Input::Shell(ShellEvent::Hotkey(HOTKEY_DOCK)) => modules.dock(cx, |d, w, cx| d.toggle_from_hotkey(w, cx)),
        Input::Shell(ShellEvent::TrayActivated | ShellEvent::TrayMenu(MENU_DOCK) | ShellEvent::SecondInstance(_)) => {
            modules.dock(cx, |d, w, cx| d.reveal_sticky(w, cx))
        }
        Input::Shell(ShellEvent::TrayMenu(MENU_QUIT)) => return true,
        Input::Shell(_) => {}
        Input::Notch(event) => match event {
            NotchEvent::ColorModeChanged | NotchEvent::AnimationSettingChanged => apply_themes(modules, cx),
            event => modules.dock(cx, |d, w, cx| d.on_notch(event, w, cx)),
        },
        Input::Win(event) => modules.dock(cx, |d, w, cx| d.on_win_event(event, w, cx)),
        Input::Media(info) => modules.dock(cx, |d, w, cx| d.set_media(info, w, cx)),
        Input::FilesChanged => {
            let changes = cx.update_global(|store: &mut Store, _| store.reload());
            apply(modules, service, changes, cx);
        }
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
    modules.dock(cx, |d, w, cx| d.store_changed(changes, w, cx));
}

/// Re-resolves both themes (theme, personalization, Windows light/dark mode and animation
/// setting) and redraws.
fn apply_themes(modules: &Modules, cx: &mut App) {
    let themes = Store::of(cx).themes();
    if Theme::of(cx).tokens() != &themes.window {
        Theme::set(themes.window, cx);
    }
    if DockTheme::of(cx).tokens() != &themes.dock {
        DockTheme::set(themes.dock, cx);
        modules.dock(cx, |d, w, cx| d.theme_changed(w, cx));
    }
}
