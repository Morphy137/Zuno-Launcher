use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Win32,
    Store,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Target {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aumid: Option<String>,
    /// Non-file launch target: `steam://...`, `::{CLSID}` shell objects, web links.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
}

impl Target {
    /// Classifies a shortcut target: real file path, or URI / shell object.
    pub fn from_link(target: Option<String>, args: Option<String>, aumid: Option<String>) -> Target {
        match target {
            Some(t) if t.starts_with("::{") || t.contains("://") => Target { uri: Some(t), args, aumid, exe: None },
            other => Target { exe: other, args, aumid, uri: None },
        }
    }
}

pub fn parent_dir(path: &str) -> Option<String> {
    std::path::Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
}

#[derive(Serialize, Clone, Debug)]
pub struct App {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub target: Target,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_location: Option<String>,
    /// Shell path usable both to launch (`explorer <path>`) and to extract an icon.
    pub shell_path: String,
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon32: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_source: Option<&'static str>,
}

impl App {
    pub fn new(name: String, kind: Kind, target: Target, shell_path: String, source: &'static str) -> App {
        let id = match kind {
            Kind::Store => format!("store:{}", target.aumid.as_deref().unwrap_or(&name).to_lowercase()),
            Kind::Win32 => match &target.exe {
                Some(exe) => {
                    let args = target.args.as_deref().filter(|a| !a.is_empty());
                    match args {
                        Some(a) => format!("win32:{}?{}", exe.to_lowercase(), a.to_lowercase()),
                        None => format!("win32:{}", exe.to_lowercase()),
                    }
                }
                None => format!("win32:{}", target.uri.as_deref().or(target.aumid.as_deref()).unwrap_or(&name).to_lowercase()),
            },
        };
        App { id, name, kind, target, install_location: None, shell_path, source, icon32: None, icon64: None, icon_source: None }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Dropped {
    pub name: String,
    pub reason: &'static str,
    pub target: String,
}

fn file_name_lower(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

/// Why an entry is not a launchable "app" (uninstallers, docs, web links), if so.
pub fn reject_reason(app: &App) -> Option<&'static str> {
    let name = app.name.to_lowercase();
    if app.kind == Kind::Store {
        return None;
    }
    let exe = app.target.exe.as_deref().map(file_name_lower).unwrap_or_default();
    let args = app.target.args.as_deref().unwrap_or("").to_lowercase();
    let text_name = ["uninstall", "uninstaller", "desinstalar", "désinstaller", "deinstallieren", "remove "];
    if exe.starts_with("unins") || exe.contains("uninstall") || exe == "msiexec.exe" && (args.contains("/x") || args.contains("/uninstall")) {
        return Some("uninstaller");
    }
    if args.contains("/uninstall") || args.contains("--uninstall") {
        return Some("uninstaller");
    }
    if text_name.iter().any(|t| name.contains(t)) {
        return Some("uninstaller");
    }
    let doc_ext = [".url", ".chm", ".html", ".htm", ".pdf", ".txt", ".rtf", ".docx", ".md", ".hlp", ".website"];
    if doc_ext.iter().any(|e| exe.ends_with(e)) {
        return Some("document-or-web-link");
    }
    if let Some(uri) = app.target.uri.as_deref() {
        if uri.starts_with("http://") || uri.starts_with("https://") {
            return Some("web-link");
        }
    }
    if exe.is_empty() && app.target.uri.is_none() && app.target.aumid.is_none() {
        return Some("no-target");
    }
    let doc_name = ["readme", "read me", "release notes", "documentation", "user guide", "user manual", "license agreement", "eula", "visit ", "website", "online help", "module docs", " docs", "report a problem", "help and support", "what's new"];
    if doc_name.iter().any(|t| name.contains(t)) || name.ends_with(" help") || name.ends_with(" manual") {
        return Some("help-or-docs");
    }
    None
}

/// Filters rejects and dedupes. First entry wins; later duplicates fill missing fields.
pub fn clean(apps: Vec<App>) -> (Vec<App>, Vec<Dropped>) {
    let mut dropped = Vec::new();
    let mut out: Vec<App> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for app in apps {
        if let Some(reason) = reject_reason(&app) {
            let target = app.target.exe.clone().or(app.target.uri.clone()).or(app.target.aumid.clone()).unwrap_or_default();
            dropped.push(Dropped { name: app.name, reason, target });
            continue;
        }
        let key = dedupe_key(&app);
        match by_key.get(&key) {
            Some(&i) => {
                let keep = &mut out[i];
                if keep.install_location.is_none() {
                    keep.install_location = app.install_location;
                }
                if keep.target.exe.is_none() {
                    keep.target.exe = app.target.exe;
                }
            }
            None => {
                by_key.insert(key, out.len());
                out.push(app);
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    (out, dropped)
}

/// Key used for dedupe and for cross-strategy comparison.
pub fn dedupe_key(app: &App) -> String {
    match app.kind {
        Kind::Store => app.id.clone(),
        Kind::Win32 => match &app.target.exe {
            Some(_) => app.id.clone(),
            None => format!("name:{}", app.name.to_lowercase()),
        },
    }
}
