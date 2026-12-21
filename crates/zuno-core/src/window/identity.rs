//! "Is this window that app?" — the identity rule from S1: window process image == target exe
//! (or the image of the process a launch started), or window AUMID == the app's AUMID /
//! AppsFolder parsing name (or the launched process' AUMID). Pure, so it is unit-tested.

use crate::{
    catalog::{CatalogApp, lookup::Lookup},
    config::{Item, Target},
};

/// What a running top-level window says about itself (lower-cased).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowIdentity {
    pub exe: Option<String>,
    pub aumid: Option<String>,
}

/// What an item is expected to look like when running (lower-cased).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppIdentity {
    /// Full executable paths.
    pub exes: Vec<String>,
    pub aumids: Vec<String>,
}

impl AppIdentity {
    /// `None` for items that never have a window of their own (folders, scripts) or that cannot
    /// be identified.
    pub fn of(item: &Item, lookup: &Lookup<'_>) -> Option<Self> {
        let app = lookup.find(item);
        let mut id = Self::default();
        match &item.target {
            Target::StoreApp { aumid } => id.add_aumid(aumid),
            Target::Win32App { path, .. } => {
                if looks_like_exe(path) {
                    id.add_exe(path);
                } else if !path.contains('\\') {
                    // Parsing names without a path are explicit AUMIDs (e.g. `Chrome`).
                    id.add_aumid(path);
                }
            }
            Target::Folder { .. } | Target::Script { .. } => return None,
        }
        if let Some(app) = app {
            id.merge_catalog(app);
        }
        (!id.is_empty()).then_some(id)
    }

    /// Explorer windows: all a folder item can be recognised by.
    pub fn explorer(windows_dir: &str) -> Self {
        let mut id = Self::default();
        id.add_exe(&format!("{}\\explorer.exe", windows_dir.trim_end_matches('\\')));
        id
    }

    pub fn is_empty(&self) -> bool {
        self.exes.is_empty() && self.aumids.is_empty()
    }

    /// Also accepts windows of `exe`, e.g. the image of the process a launch started, which
    /// resolves app execution aliases such as `wt.exe` → `WindowsTerminal.exe`.
    pub fn add_exe(&mut self, exe: &str) {
        let exe = exe.to_lowercase();
        if !self.exes.contains(&exe) {
            self.exes.push(exe);
        }
    }

    pub fn add_aumid(&mut self, aumid: &str) {
        let aumid = aumid.to_lowercase();
        if !self.aumids.contains(&aumid) {
            self.aumids.push(aumid);
        }
    }

    fn merge_catalog(&mut self, app: &CatalogApp) {
        if let Some(exe) = app.target.exe.as_deref().filter(|e| looks_like_exe(e)) {
            self.add_exe(exe);
        }
        let parsing = app.parsing_name();
        for aumid in app.target.aumid.iter().map(String::as_str).chain((!parsing.contains('\\')).then_some(parsing)) {
            self.add_aumid(aumid);
        }
    }

    pub fn matches(&self, window: &WindowIdentity) -> bool {
        let exe = window.exe.as_ref().is_some_and(|w| self.exes.iter().any(|e| e == w));
        let aumid = window.aumid.as_ref().is_some_and(|w| self.aumids.iter().any(|a| a == w));
        exe || aumid
    }

    /// Two items that would claim each other's windows (two Notepad entries): their launches
    /// must not overlap.
    pub fn overlaps(&self, other: &AppIdentity) -> bool {
        self.exes.iter().any(|e| other.exes.contains(e)) || self.aumids.iter().any(|a| other.aumids.contains(a))
    }
}

/// An absolute executable path. Parsing names such as `{KNOWNFOLDERID}\App\App.exe` are not.
fn looks_like_exe(path: &str) -> bool {
    let absolute = path.as_bytes().get(1..3) == Some(b":\\");
    absolute && has_exe_extension(path)
}

/// Case-insensitive `.exe` check that is safe on any UTF-8 path (`C:\Apps\Pokémon`).
pub(crate) fn has_exe_extension(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

/// Finds the catalog app behind a media session's source id: a Store AUMID (`Pkg!App`), an
/// explicit Win32 AUMID, or a bare executable name such as `Spotify.exe`.
pub fn app_for_source<'a>(apps: &'a [CatalogApp], source: &str) -> Option<&'a CatalogApp> {
    let source = source.to_lowercase();
    let store_id = format!("store:{source}");
    let exe_name =
        |app: &CatalogApp| app.target.exe.as_deref().and_then(|e| e.rsplit('\\').next()).map(str::to_lowercase);
    apps.iter()
        .find(|a| a.id == store_id || a.target.aumid.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&source)))
        .or_else(|| apps.iter().find(|a| a.parsing_name().eq_ignore_ascii_case(&source)))
        .or_else(|| apps.iter().find(|a| exe_name(a).as_deref() == Some(source.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::model::{AppKind, LinkTarget, SHELL_PREFIX};

    fn win32(name: &str, parsing: &str, exe: &str, aumid: Option<&str>) -> CatalogApp {
        let target = LinkTarget { exe: Some(exe.into()), aumid: aumid.map(Into::into), ..Default::default() };
        CatalogApp::new(name.into(), AppKind::Win32, target, format!("{SHELL_PREFIX}{parsing}"))
    }

    fn store(name: &str, aumid: &str) -> CatalogApp {
        let target = LinkTarget { aumid: Some(aumid.into()), ..Default::default() };
        CatalogApp::new(name.into(), AppKind::Store, target, format!("{SHELL_PREFIX}{aumid}"))
    }

    fn window(exe: Option<&str>, aumid: Option<&str>) -> WindowIdentity {
        WindowIdentity { exe: exe.map(str::to_lowercase), aumid: aumid.map(str::to_lowercase) }
    }

    #[test]
    fn win32_app_matches_by_exe_or_explicit_aumid() {
        let chrome =
            win32("Chrome", "Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe", Some("Chrome"));
        let apps = vec![chrome];
        let lookup = Lookup::new(&apps);
        let id = AppIdentity::of(&Item::from_app(&apps[0]), &lookup).unwrap();
        assert!(id.matches(&window(Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), None)));
        assert!(id.matches(&window(Some(r"C:\Other\proxy.exe"), Some("Chrome"))));
        assert!(!id.matches(&window(Some(r"C:\Windows\notepad.exe"), Some("Microsoft.Notepad"))));
    }

    #[test]
    fn store_app_matches_by_aumid_only() {
        let apps = vec![store("Calculator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")];
        let lookup = Lookup::new(&apps);
        let id = AppIdentity::of(&Item::from_app(&apps[0]), &lookup).unwrap();
        assert!(id.matches(&window(
            Some(r"C:\Windows\System32\ApplicationFrameHost.exe"),
            Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
        )));
        assert!(!id.matches(&window(Some(r"C:\Windows\System32\ApplicationFrameHost.exe"), None)));
    }

    #[test]
    fn folders_and_scripts_have_no_identity() {
        let lookup = Lookup::new(&[]);
        assert!(AppIdentity::of(&Item::folder(r"C:\Work"), &lookup).is_none());
        assert!(AppIdentity::of(&Item::script(r"C:\Work\go.ps1"), &lookup).is_none());
    }

    #[test]
    fn launched_process_image_and_aumid_extend_the_identity() {
        // `wt.exe` is an app execution alias: the window belongs to WindowsTerminal.exe.
        let mut id = AppIdentity::default();
        id.add_exe(r"C:\Users\ana\AppData\Local\Microsoft\WindowsApps\wt.exe");
        let terminal = window(
            Some(r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.21_x64__8wekyb3d8bbwe\WindowsTerminal.exe"),
            Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
        );
        assert!(!id.matches(&terminal));
        id.add_aumid("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App");
        assert!(id.matches(&terminal));
        id.add_aumid("MICROSOFT.WINDOWSTERMINAL_8WEKYB3D8BBWE!APP");
        assert_eq!(id.aumids.len(), 1, "case-insensitive dedupe");
    }

    #[test]
    fn folders_match_explorer_windows_and_overlap_each_other() {
        let a = AppIdentity::explorer(r"C:\Windows\");
        let b = AppIdentity::explorer(r"C:\Windows");
        assert!(a.matches(&window(Some(r"C:\Windows\explorer.exe"), None)));
        assert!(a.overlaps(&b));
        let mut notepad = AppIdentity::default();
        notepad.add_aumid("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App");
        assert!(!a.overlaps(&notepad));
    }

    #[test]
    fn exe_check_is_char_safe_and_case_insensitive() {
        assert!(looks_like_exe(r"C:\Apps\Pokémon\Game.EXE"));
        assert!(!looks_like_exe(r"C:\Apps\Pokémon"));
        assert!(!looks_like_exe(r"{6D809377}\App\App.exe"));
    }

    #[test]
    fn media_source_resolves_store_aumid_and_exe_name() {
        let apps = vec![
            store("Spotify", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            win32("Foobar", r"{GUID}\foobar2000\foobar2000.exe", r"C:\Apps\foobar2000\foobar2000.exe", None),
        ];
        assert_eq!(app_for_source(&apps, "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify").unwrap().name, "Spotify");
        assert_eq!(app_for_source(&apps, "foobar2000.exe").unwrap().name, "Foobar");
        assert!(app_for_source(&apps, "unknown.exe").is_none());
    }
}
