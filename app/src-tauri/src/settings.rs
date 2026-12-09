//! Settings view (SA) and quick flyout (SC): what they show and the commands they call. The view
//! is part of `HubState`, so every change reaches the page through the usual `zuno://hub` push.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WebviewWindow};
use zuno_core::{
    autostart,
    config::{
        Appearance, Config, ConfigError, ConfigStore, ExportRecord, HiddenStyle, PathEnv, TooltipStyle, UI_SCALES,
    },
    dialog::{self, SettingsFilter},
    personalize,
    theme::{self, Material, ThemeChoice},
    user_themes::UserTheme,
};

use crate::{commands::EVENT_LOCALE, dock, hotkey, hub, state::AppState, surfaces, tray};

/// Suggested file name for an export.
const EXPORT_FILE_NAME: &str = "zuno-settings.json";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    /// Real Run-key state, not the stored preference.
    start_with_windows: bool,
    /// The configured theme id (a [`theme::CHOICES`] entry or a user theme id).
    theme: String,
    /// Every selectable theme with the colors its preview card draws: built-ins, then user themes.
    themes: Vec<ThemeOption>,
    /// The personalization options as stored.
    appearance: Appearance,
    /// Accent swatches offered besides the theme's own and a custom color.
    accent_presets: [&'static str; 8],
    /// The selected theme's own accent (the "Theme default" swatch).
    theme_accent: String,
    /// The hub window's material once the options apply (transparency has no effect on solid).
    window_material: Material,
    dock: DockSettingsView,
    catalog_busy: bool,
    /// Unix seconds of the last app scan.
    catalog_scanned_at: u64,
    last_export: Option<ExportRecord>,
    version: &'static str,
    /// Interface size in percent.
    ui_scale: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockSettingsView {
    auto_hide: bool,
    hidden_style: HiddenStyle,
    edge_reveal: bool,
    hide_on_fullscreen: bool,
    tooltip_style: TooltipStyle,
    rich_card: bool,
    /// Every set, in order, and whether the dock shows it.
    sections: Vec<SectionChoice>,
}

/// A theme card in Settings › Personalization: Adaptive previews both of its palettes.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeOption {
    id: String,
    /// A user theme's name; built-ins are named by the page's dictionaries.
    name: Option<String>,
    /// The built-in palette a user theme was made from.
    base: Option<String>,
    light: ThemePreview,
    dark: Option<ThemePreview>,
}

/// Colors the preview card needs, as `--preview-<kebab-key>` values.
type ThemePreview = Vec<(String, String)>;

const PREVIEW_KEYS: [&str; 14] = [
    "surfaceTop",
    "surface",
    "panel",
    "cardTop",
    "cardBottom",
    "cardStroke",
    "stroke",
    "highlight",
    "accent",
    "textPrimary",
    "textTertiary",
    "markStart",
    "markEnd",
    "windowStroke",
];

fn preview(palette: &theme::Theme) -> ThemePreview {
    palette
        .css_variables()
        .into_iter()
        .filter(|(name, _)| PREVIEW_KEYS.iter().any(|k| name == &format!("--zuno-color-{}", kebab(k))))
        .map(|(name, value)| (name.replacen("--zuno-color-", "--preview-", 1), value))
        .collect()
}

fn kebab(camel: &str) -> String {
    camel
        .chars()
        .flat_map(|c| if c.is_ascii_uppercase() { vec!['-', c.to_ascii_lowercase()] } else { vec![c] })
        .collect()
}

fn theme_options(users: &[UserTheme]) -> Vec<ThemeOption> {
    let builtins = theme::CHOICES.iter().map(|&id| {
        let choice = ThemeChoice::parse(id, &[]);
        let light = preview(&choice.resolve(false, &[]));
        let dark = choice.follows_system().then(|| preview(&choice.resolve(true, &[])));
        ThemeOption { id: id.to_string(), name: None, base: None, light, dark }
    });
    let made = users.iter().map(|u| ThemeOption {
        id: u.id.clone(),
        name: Some(u.name.clone()),
        base: Some(u.base.clone()),
        light: preview(&u.theme()),
        dark: None,
    });
    builtins.chain(made).collect()
}

#[derive(Clone, Serialize)]
pub struct SectionChoice {
    id: String,
    name: String,
    enabled: bool,
}

/// `catalog_busy`, `scanned_at` and `users` come from [`AppState`] before its config lock is taken.
pub fn build(config: &Config, catalog_busy: bool, scanned_at: u64, users: &[UserTheme]) -> SettingsView {
    let dock = &config.dock;
    let choice = ThemeChoice::parse(&config.appearance.theme, users);
    let dark = zuno_core::platform::uses_dark_mode(true);
    let resolved = choice.resolve(dark, users);
    SettingsView {
        start_with_windows: autostart::is_enabled(),
        theme: choice.id().to_string(),
        themes: theme_options(users),
        appearance: config.appearance.clone(),
        accent_presets: personalize::ACCENT_PRESETS,
        theme_accent: resolved.color.get("accent").cloned().unwrap_or_default(),
        window_material: personalize::apply(&resolved, &config.appearance, true).material.window,
        dock: DockSettingsView {
            auto_hide: dock.auto_hide,
            hidden_style: dock.hidden_style,
            edge_reveal: dock.edge_reveal,
            hide_on_fullscreen: dock.hide_on_fullscreen,
            tooltip_style: dock.tooltip_style,
            rich_card: dock.rich_card,
            sections: config
                .sets
                .iter()
                .map(|s| SectionChoice {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    enabled: dock.sections.as_ref().is_none_or(|ids| ids.contains(&s.id)),
                })
                .collect(),
        },
        catalog_busy,
        catalog_scanned_at: scanned_at,
        last_export: config.backup.last_export.clone(),
        version: env!("CARGO_PKG_VERSION"),
        ui_scale: if UI_SCALES.contains(&config.appearance.ui_scale) { config.appearance.ui_scale } else { 100 },
    }
}

fn exe_path() -> Result<String, String> {
    std::env::current_exe().map_err(|e| e.to_string()).map(|p| p.to_string_lossy().into_owned())
}

fn apply_autostart(enabled: bool) -> Result<(), String> {
    if enabled { autostart::set(Some(&exe_path()?)) } else { autostart::set(None) }
}

#[tauri::command]
pub fn set_start_with_windows(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    let result = apply_autostart(enabled);
    if result.is_ok() {
        state.edit_config(|c| c.general.start_with_windows = enabled);
    }
    // Either way the toggle must show the real state again.
    hub::emit(&app);
    result
}

/// One dock option changed from Settings or the quick flyout.
#[derive(serde::Deserialize)]
#[serde(tag = "option", content = "value", rename_all = "camelCase")]
pub enum DockOption {
    AutoHide(bool),
    HiddenStyle(HiddenStyle),
    EdgeReveal(bool),
    HideOnFullscreen(bool),
    TooltipStyle(TooltipStyle),
    RichCard(bool),
}

#[tauri::command]
pub fn set_dock_option(app: AppHandle, state: State<'_, AppState>, change: DockOption) {
    state.edit_config(|c| match change {
        DockOption::AutoHide(v) => c.dock.auto_hide = v,
        DockOption::HiddenStyle(v) => c.dock.hidden_style = v,
        DockOption::EdgeReveal(v) => c.dock.edge_reveal = v,
        DockOption::HideOnFullscreen(v) => c.dock.hide_on_fullscreen = v,
        DockOption::TooltipStyle(v) => c.dock.tooltip_style = v,
        DockOption::RichCard(v) => c.dock.rich_card = v,
    });
    dock::apply_settings();
    hub::emit(&app);
}

/// Sets the dock shows as sections, in set order. Every set stored as "all sets" (`None`), so
/// sets created later appear in the dock too.
#[tauri::command]
pub fn set_dock_sections(app: AppHandle, state: State<'_, AppState>, ids: Vec<String>) {
    state.edit_config(|c| {
        let ordered: Vec<String> = c.sets.iter().filter(|s| ids.contains(&s.id)).map(|s| s.id.clone()).collect();
        c.dock.sections = (ordered.len() != c.sets.len()).then_some(ordered);
    });
    dock::apply_settings();
    hub::emit(&app);
}

fn owner(window: &WebviewWindow) -> isize {
    window.hwnd().map_or(0, |h| h.0 as isize)
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Exports with portable paths. `None` when the user cancels.
#[tauri::command]
pub async fn export_settings(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let filter = state.text("backup.fileType");
    let Some(path) = dialog::save_settings(
        owner(&window),
        &state.text("backup.export.dialog"),
        EXPORT_FILE_NAME,
        SettingsFilter { label: &filter },
    ) else {
        return Ok(None);
    };
    let config = state.lock().config.clone();
    ConfigStore::export(&config, Path::new(&path), &PathEnv::from_system()).map_err(|e| e.to_string())?;
    let name = file_name(&path);
    state.edit_config(|c| c.backup.last_export = Some(ExportRecord { at: now(), file: name.clone() }));
    hub::emit(&app);
    Ok(Some(name))
}

/// Why an import failed, for a localized message.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportError {
    /// Written by a newer Zuno.
    Newer,
    /// Not a Zuno settings file, or unreadable.
    Invalid,
}

/// Replaces the current setup with an exported file; paths expand for this PC. `None` on cancel.
#[tauri::command]
pub async fn import_settings(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<String>, ImportError> {
    let filter = state.text("backup.fileType");
    let Some(path) =
        dialog::pick_settings(owner(&window), &state.text("backup.import.dialog"), SettingsFilter { label: &filter })
    else {
        return Ok(None);
    };
    let mut config = ConfigStore::import(Path::new(&path), &PathEnv::from_system()).map_err(|e| match e {
        ConfigError::NewerVersion { .. } => ImportError::Newer,
        _ => ImportError::Invalid,
    })?;
    config.backup = state.lock().config.backup.clone();
    let name = file_name(&path);
    let main = app.clone();
    let _ = app.run_on_main_thread(move || apply_config(&main, config));
    Ok(Some(name))
}

/// Back to defaults (sets and pinned items included); the last-export note stays.
#[tauri::command]
pub fn reset_settings(app: AppHandle, state: State<'_, AppState>) {
    let mut config = Config::default();
    config.backup = state.lock().config.backup.clone();
    apply_config(&app, config);
}

/// Installs a whole new config and brings every live part in line with it.
fn apply_config<R: Runtime>(app: &AppHandle<R>, mut config: Config) {
    let state = app.state::<AppState>();
    let zoom = state.zoom();
    let (widgets_before, main_window) = {
        let inner = state.lock();
        (inner.config.hub.widgets.width(), inner.config.main_window)
    };
    // The window placement belongs to this PC, not to the imported or reset settings.
    config.main_window = main_window;
    let widgets_delta = (config.hub.widgets.width() - widgets_before) * zoom;
    if let Err(e) = apply_autostart(config.general.start_with_windows) {
        eprintln!("start with Windows not applied: {e}");
    }
    state.replace_config(config);
    hotkey::register_saved(app);
    tray::relabel(app);
    if let Some(main) = app.get_webview_window(surfaces::MAIN) {
        let _ = main.set_title(&state.text("main.title"));
    }
    let _ = app.emit(EVENT_LOCALE, state.locale());
    surfaces::resize_main_by(app, widgets_delta);
    crate::appearance::apply_zoom(app, zoom);
    crate::appearance::system_mode_changed(app);
    dock::apply_settings();
    hub::emit(app);
}

/// The project's public repository (About).
const PROJECT_URL: &str = "https://github.com/Morphy137/Zuno-Launcher";

/// About › Project: opens the repository in the default browser.
#[tauri::command]
pub fn open_project_page() {
    // ShellExecute can wait on the browser starting: keep the UI thread free.
    std::thread::spawn(|| {
        if let Err(e) = zuno_core::launch::open_url(PROJECT_URL) {
            eprintln!("project page not opened: {e}");
        }
    });
}

/// About › Settings folder: opens `%APPDATA%\Zuno` in Explorer.
#[tauri::command]
pub fn open_config_folder() -> Result<(), String> {
    let dir = ConfigStore::default_dir().ok_or("no settings folder")?;
    let _ = std::fs::create_dir_all(&dir);
    zuno_core::launch::launch(&zuno_core::config::Item::folder(&dir.to_string_lossy()))
}
