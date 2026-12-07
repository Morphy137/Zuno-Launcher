//! Live theming: the theme payload each page applies, the hub window's material, and switching
//! themes (Settings › Personalization, or the Windows mode under Adaptive) without a restart.

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, Runtime, WebviewWindow,
    window::{Effect, EffectsBuilder},
};
use zuno_core::{
    geometry, platform,
    theme::{self, Material, Theme},
};

use crate::{dock, hub, state::AppState, surfaces};

pub const EVENT_THEME: &str = "zuno://theme";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePayload {
    id: String,
    scheme: String,
    material: Material,
    icon_mode: String,
    variables: Vec<(String, String)>,
}

impl ThemePayload {
    /// `dock` picks the dock's material (the dock never uses a DWM backdrop).
    pub fn of(theme: &Theme, dock: bool) -> Self {
        Self {
            id: theme.id.clone(),
            scheme: theme.scheme.clone(),
            material: if dock { theme.material.dock } else { theme.material.window },
            icon_mode: theme.icon_mode.clone(),
            variables: theme.css_variables(),
        }
    }
}

/// Backdrop and DWM dark mode of the hub window. The window is always created transparent, so a
/// theme without a backdrop just clears it and the page paints an opaque surface.
pub fn apply_material<R: Runtime>(window: &WebviewWindow<R>, theme: &Theme) {
    // tao keeps the DWM dark mode in line with the window theme, also when Windows' mode changes.
    let _ = window.set_theme(Some(if theme.is_dark() { tauri::Theme::Dark } else { tauri::Theme::Light }));
    let effect = match theme.material.window {
        Material::Mica => Some(Effect::Mica),
        Material::MicaAlt => Some(Effect::Tabbed),
        Material::Solid => None,
    };
    let _ = window.set_effects(effect.map(|e| EffectsBuilder::new().effect(e).build()));
    // The DWM caption row (1 px, the top edge) takes the surface's top color, so neither the accent
    // nor a tinted backdrop line shows there; a theme or backdrop change resets it.
    if let Ok(hwnd) = window.hwnd() {
        let raw = hwnd.0 as isize;
        platform::hide_accent_border(raw);
        let top = theme.color.get("surfaceTop").and_then(|c| geometry::parse_hex_color(c));
        if let Some([r, g, b, _]) = top {
            platform::set_caption_color(raw, [r, g, b]);
        }
    }
}

/// Settings › Personalization picked a theme: store it and apply it everywhere.
#[tauri::command]
pub fn set_theme(app: AppHandle, state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    if !theme::CHOICES.contains(&id.as_str()) {
        return Err(format!("unknown theme {id}"));
    }
    state.edit_config(|c| c.appearance.theme = id);
    reload(&app);
    hub::emit(&app);
    Ok(())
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

/// The Windows light/dark mode changed; only Adaptive follows it. Callable from any thread.
pub fn system_mode_changed<R: Runtime>(app: &AppHandle<R>) {
    reload(app);
}

/// Re-resolves the theme and pushes whatever changed to the hub window, the dock and its
/// native parts (notch, shadow).
fn reload<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let (previous, next) = state.reload_theme();
    if previous.window != next.window
        && let Some(main) = app.get_webview_window(surfaces::MAIN)
    {
        let main_window = main.clone();
        let theme = next.window.clone();
        let _ = main.run_on_main_thread(move || apply_material(&main_window, &theme));
        let _ = main.emit_to(surfaces::MAIN, EVENT_THEME, ThemePayload::of(&next.window, false));
    }
    if previous.dock != next.dock {
        let _ = app.emit_to(dock::LABEL, EVENT_THEME, ThemePayload::of(&next.dock, true));
        dock::apply_theme();
    }
}
