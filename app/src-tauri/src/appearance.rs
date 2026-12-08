//! Live theming: the theme payload each page applies, the hub window's material, switching themes
//! (Settings › Personalization, or the Windows mode under Adaptive) and the personalization
//! options and user themes, all without a restart.

use std::path::Path;

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, Runtime, WebviewWindow,
    window::{Effect, EffectsBuilder},
};
use zuno_core::{
    config::{AppearancePatch, Density, IconStyle, TileSize},
    dialog::{self, SettingsFilter},
    geometry, personalize, platform,
    theme::{self, Material, Theme, ThemeChoice},
    tokens::ResolvedTheme,
    user_themes::{ThemeFileError, ThemeStore, UserTheme, is_user_id},
};

use crate::{
    dock, hub,
    state::{AppState, Themes},
    surfaces,
};

pub const EVENT_THEME: &str = "zuno://theme";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePayload {
    id: String,
    scheme: String,
    material: Material,
    icon_mode: String,
    variables: Vec<(String, String)>,
    /// Anything animates (the motion option, or Windows' "Animation effects").
    motion: bool,
    icons: IconStyle,
    tile_size: TileSize,
    labels: bool,
    density: Density,
}

impl ThemePayload {
    /// `dock` picks the dock's theme and material (the dock never uses a DWM backdrop).
    pub fn of(themes: &Themes, dock: bool) -> Self {
        let theme =
            ResolvedTheme::new(if dock { &themes.dock } else { &themes.window }, &themes.prefs, themes.animations);
        Self {
            id: theme.id.clone(),
            scheme: theme.scheme.as_str().to_string(),
            material: theme.material(dock),
            icon_mode: theme.icon_mode.as_str().to_string(),
            variables: theme.css_variables(),
            motion: theme.motion.enabled,
            icons: theme.icons,
            tile_size: theme.layout.tile_size,
            labels: theme.layout.labels,
            density: theme.layout.density,
        }
    }
}

/// Backdrop, corners and DWM dark mode of the hub window. The window is always created
/// transparent, so a theme without a backdrop just clears it and the page paints an opaque surface.
pub fn apply_material<R: Runtime>(window: &WebviewWindow<R>, theme: &Theme) {
    // tao keeps the DWM dark mode in line with the window theme, also when Windows' mode changes.
    let _ = window.set_theme(Some(if theme.is_dark() { tauri::Theme::Dark } else { tauri::Theme::Light }));
    let effect = match theme.material.window {
        Material::Mica => Some(Effect::Mica),
        Material::MicaAlt => Some(Effect::Tabbed),
        Material::Acrylic => Some(Effect::Acrylic),
        Material::Solid => None,
    };
    let _ = window.set_effects(effect.map(|e| EffectsBuilder::new().effect(e).build()));
    // The DWM caption row (1 px, the top edge) takes the surface's top color, so neither the accent
    // nor a tinted backdrop line shows there; a theme or backdrop change resets it.
    if let Ok(hwnd) = window.hwnd() {
        let raw = hwnd.0 as isize;
        platform::hide_accent_border(raw);
        platform::set_rounded_corners(raw, personalize::rounded_window(theme));
        let top = theme.color.get("surfaceTop").and_then(|c| geometry::parse_hex_color(c));
        if let Some([r, g, b, _]) = top {
            platform::set_caption_color(raw, [r, g, b]);
        }
    }
}

/// Settings › Personalization picked a theme (built-in, Adaptive or a user theme): store it and
/// apply it everywhere.
#[tauri::command]
pub fn set_theme(app: AppHandle, state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let known = theme::CHOICES.contains(&id.as_str()) || state.user_themes().iter().any(|u| u.id == id);
    if !known {
        return Err(format!("unknown theme {id}"));
    }
    state.edit_config(|c| c.appearance.theme = id);
    apply(&app);
    Ok(())
}

/// Settings › Personalization changed options (see [`AppearancePatch`]).
#[tauri::command]
pub fn set_appearance(app: AppHandle, state: tauri::State<'_, AppState>, patch: AppearancePatch) -> Result<(), String> {
    let current = state.lock().config.appearance.clone();
    let next = patch.apply(&current)?;
    state.edit_config(|c| c.appearance = next);
    apply(&app);
    Ok(())
}

/// Every personalization option back to its default; the theme and interface size stay.
#[tauri::command]
pub fn reset_personalization(app: AppHandle, state: tauri::State<'_, AppState>) {
    state.edit_config(|c| c.appearance.reset_personalization());
    apply(&app);
}

/// "Save as theme": the current look (theme plus accent, material, transparency and corners)
/// becomes a user theme, which is then selected with those options back at their defaults, so
/// nothing changes on screen. Returns the new theme's id.
#[tauri::command]
pub fn save_theme(app: AppHandle, state: tauri::State<'_, AppState>, name: String) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("empty name".into());
    }
    let users = state.user_themes();
    let prefs = state.lock().config.appearance.clone();
    let dark = platform::uses_dark_mode(true);
    let base = ThemeChoice::parse(&prefs.theme, &users).base(dark, &users);
    let id = ThemeStore::new_id(name, &users);
    let captured = UserTheme::capture(&id, name, &base, &state.window_theme());
    state.theme_store.save(&captured).map_err(|e| e.to_string())?;
    state.reload_user_themes();
    state.edit_config(|c| {
        let a = &mut c.appearance;
        a.theme = id.clone();
        a.accent = None;
        a.material = Default::default();
        a.transparency = None;
        a.corners = Default::default();
    });
    apply(&app);
    Ok(id)
}

#[tauri::command]
pub fn duplicate_theme(app: AppHandle, state: tauri::State<'_, AppState>, id: String) -> Result<String, String> {
    let users = state.user_themes();
    let source = users.iter().find(|u| u.id == id).ok_or("unknown theme")?;
    let name = state.text("settings.theme.copyName").replace("{name}", &source.name);
    let copy = UserTheme { id: ThemeStore::new_id(&name, &users), name, ..source.clone() };
    state.theme_store.save(&copy).map_err(|e| e.to_string())?;
    state.reload_user_themes();
    hub::emit(&app);
    Ok(copy.id)
}

/// Deletes a user theme; when it was in use, its base theme takes over.
#[tauri::command]
pub fn delete_theme(app: AppHandle, state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let base = state.user_themes().into_iter().find(|u| u.id == id).ok_or("unknown theme")?.base;
    state.theme_store.delete(&id).map_err(|e| e.to_string())?;
    state.reload_user_themes();
    if state.lock().config.appearance.theme == id {
        state.edit_config(|c| c.appearance.theme = base);
    }
    apply(&app);
    Ok(())
}

fn owner<R: Runtime>(window: &WebviewWindow<R>) -> isize {
    window.hwnd().map_or(0, |h| h.0 as isize)
}

/// Saves a user theme as a shareable file. `None` when the user cancels.
#[tauri::command]
pub async fn export_theme(
    window: WebviewWindow,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
    let theme = state.user_themes().into_iter().find(|u| u.id == id).ok_or("unknown theme")?;
    let filter = state.text("settings.theme.fileType");
    let suggested = format!("{}.json", theme.id.trim_start_matches(zuno_core::user_themes::ID_PREFIX));
    let Some(path) = dialog::save_settings(
        owner(&window),
        &state.text("settings.theme.export.dialog"),
        &suggested,
        SettingsFilter { label: &filter },
    ) else {
        return Ok(None);
    };
    std::fs::write(&path, theme.to_json()).map_err(|e| e.to_string())?;
    Ok(Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// Why a theme import failed, for a localized message.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeImportError {
    Newer,
    Invalid,
}

/// Adds a theme file and selects it. Returns its name; `None` on cancel.
#[tauri::command]
pub async fn import_theme(
    app: AppHandle,
    window: WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Option<String>, ThemeImportError> {
    let filter = state.text("settings.theme.fileType");
    let Some(path) = dialog::pick_settings(
        owner(&window),
        &state.text("settings.theme.import.dialog"),
        SettingsFilter { label: &filter },
    ) else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&path).map_err(|_| ThemeImportError::Invalid)?;
    let parsed = UserTheme::parse(&text, "user-import").map_err(|e| match e {
        ThemeFileError::Newer => ThemeImportError::Newer,
        _ => ThemeImportError::Invalid,
    })?;
    let users = state.user_themes();
    let theme = UserTheme { id: ThemeStore::new_id(&parsed.name, &users), ..parsed };
    debug_assert!(is_user_id(&theme.id));
    state.theme_store.save(&theme).map_err(|_| ThemeImportError::Invalid)?;
    state.reload_user_themes();
    state.edit_config(|c| c.appearance.theme = theme.id.clone());
    let main = app.clone();
    let _ = app.run_on_main_thread(move || apply(&main));
    Ok(Some(theme.name))
}

pub const EVENT_UI_SCALE: &str = "zuno://ui-scale";

/// Settings › Personalization › Interface size: zooms every page and resizes the main window and
/// the dock to match, live.
#[tauri::command]
pub fn set_ui_scale(app: AppHandle, state: tauri::State<'_, AppState>, percent: u32) -> Result<(), String> {
    if !zuno_core::config::UI_SCALES.contains(&percent) {
        return Err(format!("unsupported interface size {percent}"));
    }
    let from = state.zoom();
    state.edit_config(|c| c.appearance.ui_scale = percent);
    apply_zoom(&app, from);
    hub::emit(&app);
    Ok(())
}

/// Brings every surface to the configured interface size (after a change, an import or a reset).
pub fn apply_zoom<R: Runtime>(app: &AppHandle<R>, from: f64) {
    let to = app.state::<AppState>().zoom();
    if (to - from).abs() < f64::EPSILON {
        return;
    }
    let _ = app.emit(EVENT_UI_SCALE, to);
    surfaces::rescale_main(app, from, to);
    dock::apply_zoom(to);
}

/// The Windows light/dark mode or animation setting changed; only Adaptive and "Follow Windows"
/// motion follow them. Callable from any thread.
pub fn system_mode_changed<R: Runtime>(app: &AppHandle<R>) {
    reload(app);
}

/// A theme or option changed: push it everywhere, and the Settings view.
fn apply<R: Runtime>(app: &AppHandle<R>) {
    reload(app);
    hub::emit(app);
}

/// Re-resolves the theme and pushes whatever changed to the hub window, the dock and its native
/// parts (notch, shadow, shape).
fn reload<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let (previous, next) = state.reload_theme();
    let window_changed =
        previous.window != next.window || previous.prefs != next.prefs || previous.animations != next.animations;
    if window_changed && let Some(main) = app.get_webview_window(surfaces::MAIN) {
        if previous.window != next.window {
            let main_window = main.clone();
            let theme = next.window.clone();
            let _ = main.run_on_main_thread(move || apply_material(&main_window, &theme));
        }
        let _ = main.emit_to(surfaces::MAIN, EVENT_THEME, ThemePayload::of(&next, false));
    }
    let dock_changed = previous.dock != next.dock
        || previous.prefs.icons != next.prefs.icons
        || previous.animations != next.animations;
    if dock_changed {
        let _ = app.emit_to(dock::LABEL, EVENT_THEME, ThemePayload::of(&next, true));
        dock::apply_theme();
    }
}
