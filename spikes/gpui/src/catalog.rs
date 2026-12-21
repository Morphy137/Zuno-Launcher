//! Reads the real Zuno catalog cache (`%LOCALAPPDATA%\Zuno\catalog.json` + `icons/`) so the
//! spike shows real app icons without pulling in `zuno-core`.

use std::path::PathBuf;

use gpui::SharedString;
use serde::Deserialize;

#[derive(Clone)]
pub struct AppEntry {
    pub name: SharedString,
    pub icon: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Catalog {
    apps: Vec<RawApp>,
}

#[derive(Deserialize)]
struct RawApp {
    name: String,
    icon: Option<String>,
}

pub fn load() -> Vec<AppEntry> {
    let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Zuno")) else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(dir.join("catalog.json")) else {
        return Vec::new();
    };
    let Ok(catalog) = serde_json::from_str::<Catalog>(&text) else {
        return Vec::new();
    };
    catalog
        .apps
        .into_iter()
        .map(|app| {
            let icon = app.icon.and_then(|stem| {
                ["64", "32"]
                    .iter()
                    .map(|size| dir.join("icons").join(format!("{stem}-{size}.png")))
                    .find(|path| path.exists())
            });
            AppEntry { name: app.name.into(), icon }
        })
        .filter(|app| app.icon.is_some())
        .collect()
}

/// Eight recognizable apps for the dock, falling back to the first ones with icons.
pub fn dock_apps(apps: &[AppEntry]) -> Vec<AppEntry> {
    let wanted = ["Explorador", "Explorer", "Edge", "Chrome", "Visual Studio Code", "Terminal", "Spotify", "Discord", "Steam", "Notepad", "Bloc de notas", "Firefox", "Word", "Excel", "Configuración", "Settings"];
    let mut picked: Vec<AppEntry> = Vec::new();
    for key in wanted {
        if picked.len() == 8 {
            break;
        }
        if let Some(app) = apps.iter().find(|a| a.name.contains(key) && !picked.iter().any(|p| p.name == a.name)) {
            picked.push(app.clone());
        }
    }
    for app in apps {
        if picked.len() == 8 {
            break;
        }
        if !picked.iter().any(|p| p.name == app.name) {
            picked.push(app.clone());
        }
    }
    picked
}
