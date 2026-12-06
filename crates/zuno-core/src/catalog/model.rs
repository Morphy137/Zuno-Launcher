//! Catalog entries and the pure rules around them: classification, filtering, dedupe and
//! fingerprints. Nothing here touches the OS, so it is fully unit-tested.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Prefix turning an AppsFolder parsing name into a launchable shell path.
pub const SHELL_PREFIX: &str = "shell:AppsFolder\\";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppKind {
    Win32,
    Store,
}

/// What a classic shortcut points at: a file, or a non-file target such as `steam://…` or a
/// `::{CLSID}` shell object.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkTarget {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aumid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
}

impl LinkTarget {
    pub fn from_link(target: Option<String>, args: Option<String>, aumid: Option<String>) -> Self {
        match target {
            Some(t) if t.starts_with("::{") || t.contains("://") => Self { uri: Some(t), args, aumid, exe: None },
            exe => Self { exe, args, aumid, uri: None },
        }
    }
}

/// One launchable app of the Start "All apps" list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogApp {
    /// Stable key: `store:<aumid>` or `win32:<exe>[?<args>]`, lower-cased.
    pub id: String,
    pub name: String,
    pub kind: AppKind,
    pub target: LinkTarget,
    /// `shell:AppsFolder\<parsing name>`: launches every kind of entry.
    pub shell_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_location: Option<String>,
    /// Changes when the icon may have changed (see [`win32_fingerprint`], [`store_fingerprint`]).
    pub fingerprint: String,
    /// Icon file stem in the `icons` folder (`<stem>-32.png`, `<stem>-64.png`), once extracted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl CatalogApp {
    pub fn new(name: String, kind: AppKind, target: LinkTarget, shell_path: String) -> Self {
        let id = app_id(kind, &target, &name);
        Self { id, name, kind, target, shell_path, install_location: None, fingerprint: String::new(), icon: None }
    }

    /// The AppsFolder parsing name, i.e. the launch handle without the `shell:` prefix.
    pub fn parsing_name(&self) -> &str {
        self.shell_path.strip_prefix(SHELL_PREFIX).unwrap_or(&self.shell_path)
    }
}

pub fn app_id(kind: AppKind, target: &LinkTarget, name: &str) -> String {
    match kind {
        AppKind::Store => format!("store:{}", target.aumid.as_deref().unwrap_or(name).to_lowercase()),
        AppKind::Win32 => match &target.exe {
            // Arguments tell apart entries sharing one exe (Git Bash/CMD, VS developer prompts).
            Some(exe) => match target.args.as_deref().filter(|a| !a.is_empty()) {
                Some(args) => format!("win32:{}?{}", exe.to_lowercase(), args.to_lowercase()),
                None => format!("win32:{}", exe.to_lowercase()),
            },
            None => {
                format!("win32:{}", target.uri.as_deref().or(target.aumid.as_deref()).unwrap_or(name).to_lowercase())
            }
        },
    }
}

/// Win32 icon fingerprint: the exe changes size or mtime when the app is updated.
pub fn win32_fingerprint(exe: &str, size: u64, modified_secs: u64) -> String {
    format!("exe:{}|{size}|{modified_secs}", exe.to_lowercase())
}

/// Store icon fingerprint: the package full name embeds the version.
pub fn store_fingerprint(package_full_name: &str) -> String {
    format!("pkg:{package_full_name}")
}

/// Why an entry is not a launchable app (uninstaller, document, web link), if so.
pub fn reject_reason(app: &CatalogApp) -> Option<&'static str> {
    if app.kind == AppKind::Store {
        return None;
    }
    let name = app.name.to_lowercase();
    let exe = app.target.exe.as_deref().map(file_name_lower).unwrap_or_default();
    let args = app.target.args.as_deref().unwrap_or("").to_lowercase();
    if exe.starts_with("unins")
        || exe.contains("uninstall")
        || exe == "msiexec.exe" && (args.contains("/x") || args.contains("/uninstall"))
        || args.contains("/uninstall")
        || args.contains("--uninstall")
    {
        return Some("uninstaller");
    }
    const UNINSTALL_NAMES: [&str; 6] =
        ["uninstall", "uninstaller", "desinstalar", "désinstaller", "deinstallieren", "remove "];
    if UNINSTALL_NAMES.iter().any(|t| name.contains(t)) {
        return Some("uninstaller");
    }
    const DOC_EXTENSIONS: [&str; 11] =
        [".url", ".chm", ".html", ".htm", ".pdf", ".txt", ".rtf", ".docx", ".md", ".hlp", ".website"];
    if DOC_EXTENSIONS.iter().any(|e| exe.ends_with(e)) {
        return Some("document-or-web-link");
    }
    if app.target.uri.as_deref().is_some_and(|u| u.starts_with("http://") || u.starts_with("https://")) {
        return Some("web-link");
    }
    if exe.is_empty() && app.target.uri.is_none() && app.target.aumid.is_none() {
        return Some("no-target");
    }
    // English-only heuristics; a user-editable hidden-apps list is the real fix (see FINDINGS).
    const DOC_NAMES: [&str; 16] = [
        "readme",
        "read me",
        "release notes",
        "documentation",
        "user guide",
        "user manual",
        "license agreement",
        "eula",
        "visit ",
        "website",
        "online help",
        "module docs",
        " docs",
        "report a problem",
        "help and support",
        "what's new",
    ];
    if DOC_NAMES.iter().any(|t| name.contains(t)) || name.ends_with(" help") || name.ends_with(" manual") {
        return Some("help-or-docs");
    }
    None
}

fn file_name_lower(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

/// Drops rejected entries and merges duplicates (first entry wins, later ones fill gaps), then
/// sorts by name.
pub fn clean(apps: Vec<CatalogApp>) -> Vec<CatalogApp> {
    let mut out: Vec<CatalogApp> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for app in apps {
        if reject_reason(&app).is_some() {
            continue;
        }
        let key = dedupe_key(&app);
        match index.get(&key) {
            Some(&i) => {
                let kept = &mut out[i];
                kept.install_location = kept.install_location.take().or(app.install_location);
                kept.target.exe = kept.target.exe.take().or(app.target.exe);
            }
            None => {
                index.insert(key, out.len());
                out.push(app);
            }
        }
    }
    out.sort_by_cached_key(|a| a.name.to_lowercase());
    out
}

fn dedupe_key(app: &CatalogApp) -> String {
    match (app.kind, &app.target.exe) {
        (AppKind::Win32, None) => format!("name:{}", app.name.to_lowercase()),
        _ => app.id.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win32(name: &str, exe: Option<&str>, args: Option<&str>) -> CatalogApp {
        let target = LinkTarget::from_link(exe.map(Into::into), args.map(Into::into), None);
        CatalogApp::new(name.into(), AppKind::Win32, target, format!("{SHELL_PREFIX}{name}"))
    }

    fn store(name: &str, aumid: &str) -> CatalogApp {
        let target = LinkTarget { aumid: Some(aumid.into()), ..Default::default() };
        CatalogApp::new(name.into(), AppKind::Store, target, format!("{SHELL_PREFIX}{aumid}"))
    }

    #[test]
    fn ids_are_stable_and_case_insensitive() {
        assert_eq!(win32("Code", Some(r"C:\Apps\Code.exe"), None).id, r"win32:c:\apps\code.exe");
        assert_eq!(
            win32("Bash", Some(r"C:\Git\git.exe"), Some("--Cd-to-Home")).id,
            r"win32:c:\git\git.exe?--cd-to-home"
        );
        assert_eq!(store("Calc", "Microsoft.Calc_8wekyb3d8bbwe!App").id, "store:microsoft.calc_8wekyb3d8bbwe!app");
        assert_eq!(win32("Steam Game", Some("steam://rungameid/1"), None).id, "win32:steam://rungameid/1");
    }

    #[test]
    fn non_file_targets_become_uris() {
        let t = LinkTarget::from_link(Some("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into()), None, None);
        assert!(t.exe.is_none() && t.uri.is_some());
        assert!(LinkTarget::from_link(Some(r"C:\a.exe".into()), None, None).exe.is_some());
    }

    #[test]
    fn filters_uninstallers_docs_and_links() {
        let reject = |a: CatalogApp| reject_reason(&a);
        assert_eq!(
            reject(win32("Uninstall Node.js", Some(r"C:\Windows\System32\msiexec.exe"), Some("/x{ABC}"))),
            Some("uninstaller")
        );
        assert_eq!(reject(win32("Remove App", Some(r"C:\App\unins000.exe"), None)), Some("uninstaller"));
        assert_eq!(reject(win32("Docs", Some(r"C:\App\manual.pdf"), None)), Some("document-or-web-link"));
        assert_eq!(reject(win32("Site", Some("https://example.com"), None)), Some("web-link"));
        assert_eq!(reject(win32("Release Notes", Some(r"C:\App\app.exe"), None)), Some("help-or-docs"));
        assert_eq!(reject(win32("Empty", None, None)), Some("no-target"));
        assert_eq!(reject(win32("Code", Some(r"C:\Apps\Code.exe"), None)), None);
        // Store apps are never filtered, even with a "help" name.
        assert_eq!(reject(store("Get Help", "Microsoft.GetHelp_8wekyb3d8bbwe!App")), None);
        // Non-file Win32 entries that are real apps stay.
        assert_eq!(reject(win32("Steam Game", Some("steam://rungameid/1"), None)), None);
    }

    #[test]
    fn dedupe_merges_same_target_but_keeps_distinct_args() {
        let mut dup = win32("Code (2)", Some(r"C:\Apps\Code.exe"), None);
        dup.install_location = Some(r"C:\Apps".into());
        let apps = vec![
            win32("Code", Some(r"C:\apps\code.exe"), None),
            dup,
            win32("Git Bash", Some(r"C:\Git\git.exe"), Some("--bash")),
            win32("Git CMD", Some(r"C:\Git\git.exe"), Some("--cmd")),
            store("Calc", "Microsoft.Calc_8wekyb3d8bbwe!App"),
            store("Calc again", "microsoft.calc_8wekyb3d8bbwe!app"),
        ];
        let cleaned = clean(apps);
        let names: Vec<_> = cleaned.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Calc", "Code", "Git Bash", "Git CMD"]);
        // The kept entry inherits what the duplicate knew.
        assert_eq!(cleaned[1].install_location.as_deref(), Some(r"C:\Apps"));
    }

    #[test]
    fn clean_sorts_case_insensitively() {
        let apps = vec![
            win32("beta", Some(r"C:\b.exe"), None),
            win32("Alpha", Some(r"C:\a.exe"), None),
            win32("Zeta", Some(r"C:\z.exe"), None),
        ];
        let names: Vec<_> = clean(apps).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Alpha", "beta", "Zeta"]);
    }

    #[test]
    fn fingerprints_follow_what_changes_the_icon() {
        let a = win32_fingerprint(r"C:\Apps\Code.exe", 100, 5);
        assert_eq!(a, win32_fingerprint(r"c:\apps\code.exe", 100, 5));
        assert_ne!(a, win32_fingerprint(r"C:\Apps\Code.exe", 101, 5));
        assert_ne!(a, win32_fingerprint(r"C:\Apps\Code.exe", 100, 6));
        assert_ne!(store_fingerprint("A_1.0.0.0_x64__x"), store_fingerprint("A_1.0.1.0_x64__x"));
    }

    #[test]
    fn parsing_name_strips_the_shell_prefix() {
        let app = store("Calc", "Microsoft.Calc_8wekyb3d8bbwe!App");
        assert_eq!(app.parsing_name(), "Microsoft.Calc_8wekyb3d8bbwe!App");
    }
}
