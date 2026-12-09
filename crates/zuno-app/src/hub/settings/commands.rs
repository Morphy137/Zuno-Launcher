//! What the settings buttons do (`settings.rs` and `appearance.rs` of the Tauri app): start with
//! Windows, backup, themes, the colour picker, the app scan and the About links. Dialogs and
//! scans run off the UI thread.

use std::path::Path;

use zuno_core::{
    catalog::helper,
    config::{Config, ConfigError, ConfigStore, ExportRecord, Item, PathEnv},
    dialog::{self, SettingsFilter},
    personalize, platform,
    theme::ThemeChoice,
    user_themes::{ID_PREFIX, NAME_MAX, ThemeFileError, ThemeStore, UserTheme},
};
use zuno_shell::gpui::{BorrowAppContext as _, Context, SharedString, Window};
use zuno_ui::i18n::{t, t_with};

use super::{Hub, Notice, edit};
use crate::{
    app::{Input, Inputs},
    bridge,
    hotkeys::HotkeyCommand,
    state::{Changes, Store},
};

/// Suggested file name for an export.
const EXPORT_FILE_NAME: &str = "zuno-settings.json";
const PROJECT_URL: &str = "https://github.com/Morphy137/Zuno-Launcher";

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// A theme file was added or removed: the surfaces re-resolve.
fn themes_changed(cx: &mut Context<Hub>) {
    cx.update_global(|store: &mut Store, _| store.reload_user_themes());
    cx.global::<Inputs>().send(Input::StoreEdited(Changes { themes: true, ..Changes::default() }));
}

impl Hub {
    pub(super) fn set_startup(&mut self, enabled: bool, cx: &mut Context<Self>) {
        match bridge::set_autostart(enabled) {
            Ok(()) => {
                self.settings.startup_failed = false;
                edit(cx, |c| c.general.start_with_windows = enabled);
            }
            Err(e) => {
                eprintln!("start with Windows not applied: {e}");
                self.settings.startup_failed = true;
            }
        }
        // Either way the toggle shows the real state.
        self.settings.refresh(cx);
        cx.notify();
    }

    /// Runs `ask` (a modal dialog) off the UI thread, then `then` with its answer, if any.
    fn ask<T: Send + 'static>(
        &mut self,
        ask: impl FnOnce(isize) -> Option<T> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = self.hwnd;
        let answer = cx.background_executor().spawn(async move { ask(owner) });
        cx.spawn_in(window, async move |this, cx| {
            let Some(value) = answer.await else { return };
            let _ = this.update_in(cx, |hub, window, cx| {
                then(hub, value, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn pick_accent(&mut self, initial: [u8; 3], window: &mut Window, cx: &mut Context<Self>) {
        self.ask(
            move |owner| dialog::pick_color(owner, initial),
            |_, [r, g, b], _, cx| {
                edit(cx, |c| c.appearance.accent = Some(format!("#{r:02X}{g:02X}{b:02X}")));
            },
            window,
            cx,
        );
    }

    // ---- Backup ---------------------------------------------------------------------------------

    pub(super) fn export_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, filter) = (t(cx, "backup.export.dialog"), t(cx, "backup.fileType"));
        self.ask(
            move |owner| dialog::save_settings(owner, &title, EXPORT_FILE_NAME, SettingsFilter { label: &filter }),
            |hub, path, _, cx| {
                let config = Store::of(cx).config.clone();
                if let Err(e) = ConfigStore::export(&config, Path::new(&path), &PathEnv::from_system()) {
                    eprintln!("settings not exported: {e}");
                    let text = t(cx, "settings.backup.export.failed");
                    hub.settings.backup_notice = Some(Notice { text, error: true });
                    return;
                }
                let at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                edit(cx, |c| c.backup.last_export = Some(ExportRecord { at, file: file_name(&path) }));
                // The info bar shows the new last export.
                hub.settings.backup_notice = None;
            },
            window,
            cx,
        );
    }

    pub(super) fn import_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, filter) = (t(cx, "backup.import.dialog"), t(cx, "backup.fileType"));
        self.ask(
            move |owner| dialog::pick_settings(owner, &title, SettingsFilter { label: &filter }),
            |hub, path, window, cx| match ConfigStore::import(Path::new(&path), &PathEnv::from_system()) {
                Ok(mut config) => {
                    // Desktop widgets are placed on this PC's screens and never exported.
                    config.desktop_widgets = Store::of(cx).config.desktop_widgets.clone();
                    hub.apply_config(config, window, cx);
                    let name = file_name(&path);
                    let text = t_with(cx, "settings.backup.imported", &[("file", &name)]);
                    hub.settings.backup_notice = Some(Notice { text, error: false });
                }
                Err(e) => {
                    let key = match e {
                        ConfigError::NewerVersion { .. } => "settings.backup.import.newer",
                        _ => "settings.backup.import.invalid",
                    };
                    hub.settings.backup_notice = Some(Notice { text: t(cx, key), error: true });
                }
            },
            window,
            cx,
        );
    }

    /// Back to defaults (sets and pinned items included); the last-export note stays.
    pub(super) fn reset_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.confirm_reset = false;
        self.apply_config(Config::default(), window, cx);
        let text = t(cx, "settings.backup.resetDone");
        self.settings.backup_notice = Some(Notice { text, error: false });
        self.focus_settings(window, cx);
    }

    /// Installs a whole new config and brings every live part in line with it.
    fn apply_config(&mut self, mut config: Config, window: &mut Window, cx: &mut Context<Self>) {
        let current = Store::of(cx).config.clone();
        // The backup note and the window placement belong to this PC.
        config.backup = current.backup.clone();
        config.main_window = current.main_window;
        let delta = (config.hub.widgets.width() - current.hub.widgets.width()) * self.zoom(cx);
        let before = [current.general.hotkey.clone(), current.dock.hotkey.clone()];
        if let Err(e) = bridge::set_autostart(config.general.start_with_windows) {
            eprintln!("start with Windows not applied: {e}");
        }
        edit(cx, |c| *c = config);
        cx.global::<Inputs>().send(Input::Hotkey(HotkeyCommand::Reload { before }));
        self.collapsed_choice = None;
        if delta != 0.0 {
            self.widen(delta, window, cx);
        }
    }

    // ---- Themes ---------------------------------------------------------------------------------

    fn theme_failed(&mut self, error: impl std::fmt::Display, cx: &mut Context<Self>) {
        eprintln!("theme action failed: {error}");
        let text = t(cx, "settings.theme.notice.failed");
        self.settings.theme_notice = Some(Notice { text, error: true });
        cx.notify();
    }

    fn theme_done(&mut self, text: Option<SharedString>, cx: &mut Context<Self>) {
        self.settings.theme_notice = text.map(|text| Notice { text, error: false });
        cx.notify();
    }

    /// "Save as theme": the current look becomes a user theme, selected with accent, material,
    /// transparency and corners back at their defaults, so nothing changes on screen.
    pub(super) fn save_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.theme_dialog_open {
            return;
        }
        let name: String = self.settings.theme_name.read(cx).value().trim().chars().take(NAME_MAX).collect();
        if name.is_empty() {
            return;
        }
        self.close_theme_dialog(window, cx);
        let store = Store::of(cx);
        let users = &store.user_themes;
        let prefs = &store.config.appearance;
        let dark = platform::uses_dark_mode(true);
        let choice = ThemeChoice::parse(&prefs.theme, users);
        let current = personalize::apply(&choice.resolve(dark, users), prefs, platform::animations_enabled());
        let id = ThemeStore::new_id(&name, users);
        let captured = UserTheme::capture(&id, &name, &choice.base(dark, users), &current);
        if let Err(e) = store.theme_store().save(&captured) {
            self.theme_failed(e, cx);
            return;
        }
        themes_changed(cx);
        edit(cx, |c| {
            let a = &mut c.appearance;
            a.theme = id;
            a.accent = None;
            a.material = Default::default();
            a.transparency = None;
            a.corners = Default::default();
        });
        let text = t_with(cx, "settings.theme.notice.saved", &[("name", &name)]);
        self.theme_done(Some(text), cx);
    }

    pub(super) fn duplicate_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        let store = Store::of(cx);
        let Some(source) = store.user_themes.iter().find(|u| u.id == id) else { return };
        let name = t_with(cx, "settings.theme.copyName", &[("name", &source.name)]).to_string();
        let copy = UserTheme { id: ThemeStore::new_id(&name, &store.user_themes), name, ..source.clone() };
        match store.theme_store().save(&copy) {
            Ok(()) => {
                themes_changed(cx);
                self.theme_done(None, cx);
            }
            Err(e) => self.theme_failed(e, cx),
        }
    }

    /// Deletes a user theme; when it was in use, its base theme takes over.
    pub(super) fn delete_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_theme_dialog(window, cx);
        let store = Store::of(cx);
        let Some(base) = store.user_themes.iter().find(|u| u.id == id).map(|u| u.base.clone()) else { return };
        let in_use = store.config.appearance.theme == id;
        if let Err(e) = store.theme_store().delete(id) {
            self.theme_failed(e, cx);
            return;
        }
        themes_changed(cx);
        if in_use {
            edit(cx, |c| c.appearance.theme = base);
        }
        self.theme_done(None, cx);
    }

    pub(super) fn export_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(theme) = Store::of(cx).user_themes.iter().find(|u| u.id == id).cloned() else { return };
        let (title, filter) = (t(cx, "settings.theme.export.dialog"), t(cx, "settings.theme.fileType"));
        let suggested = format!("{}.json", theme.id.trim_start_matches(ID_PREFIX));
        self.ask(
            move |owner| dialog::save_settings(owner, &title, &suggested, SettingsFilter { label: &filter }),
            move |hub, path, _, cx| match std::fs::write(&path, theme.to_json()) {
                Ok(()) => {
                    let name = file_name(&path);
                    let text = t_with(cx, "settings.theme.notice.exported", &[("file", &name)]);
                    hub.theme_done(Some(text), cx);
                }
                Err(e) => hub.theme_failed(e, cx),
            },
            window,
            cx,
        );
    }

    /// Adds a theme file and selects it.
    pub(super) fn import_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, filter) = (t(cx, "settings.theme.import.dialog"), t(cx, "settings.theme.fileType"));
        self.ask(
            move |owner| dialog::pick_settings(owner, &title, SettingsFilter { label: &filter }),
            |hub, path, _, cx| {
                let parsed = std::fs::read_to_string(&path)
                    .map_err(|_| ThemeFileError::Invalid)
                    .and_then(|text| UserTheme::parse(&text, "user-import"));
                let store = Store::of(cx);
                let saved = parsed.and_then(|parsed| {
                    let id = ThemeStore::new_id(&parsed.name, &store.user_themes);
                    let theme = UserTheme { id, ..parsed };
                    store.theme_store().save(&theme).map_err(|_| ThemeFileError::Invalid)?;
                    Ok(theme)
                });
                match saved {
                    Ok(theme) => {
                        themes_changed(cx);
                        let text = t_with(cx, "settings.theme.notice.imported", &[("name", &theme.name)]);
                        edit(cx, |c| c.appearance.theme = theme.id);
                        hub.theme_done(Some(text), cx);
                    }
                    Err(e) => {
                        let key = match e {
                            ThemeFileError::Newer => "settings.theme.notice.newer",
                            _ => "settings.theme.notice.invalid",
                        };
                        hub.settings.theme_notice = Some(Notice { text: t(cx, key), error: true });
                    }
                }
            },
            window,
            cx,
        );
    }

    // ---- Apps and About -------------------------------------------------------------------------

    /// Scans the installed apps again in a helper process.
    pub(super) fn refresh_catalog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.settings.catalog_busy, true) {
            return;
        }
        cx.notify();
        let cache_dir = Store::of(cx).cache().dir().to_path_buf();
        let scan = cx.background_executor().spawn(async move {
            let exe = std::env::current_exe()?;
            helper::spawn(&exe, &cache_dir)?.wait()
        });
        cx.spawn_in(window, async move |this, cx| {
            match scan.await {
                Ok(status) if status.success() => {}
                Ok(status) => eprintln!("catalog helper exited with {status}"),
                Err(e) => eprintln!("catalog helper not run: {e}"),
            }
            let _ = this.update(cx, |hub, cx| {
                hub.settings.catalog_busy = false;
                cx.global::<Inputs>().send(Input::FilesChanged);
                hub.settings.refresh(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_project_page(&self) {
        // ShellExecute can wait on the browser starting: keep the UI thread free.
        std::thread::spawn(|| {
            if let Err(e) = zuno_core::launch::open_url(PROJECT_URL) {
                eprintln!("project page not opened: {e}");
            }
        });
    }

    pub(super) fn open_config_folder(&self) {
        let Some(dir) = ConfigStore::default_dir() else { return };
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&dir);
            if let Err(e) = zuno_core::launch::launch(&Item::folder(&dir.to_string_lossy())) {
                eprintln!("settings folder not opened: {e}");
            }
        });
    }
}
