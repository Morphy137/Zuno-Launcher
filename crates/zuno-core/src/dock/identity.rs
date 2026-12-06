//! "Is this window that app?" — the identity rule from S1: window process image == target exe,
//! or window AUMID == the app's AUMID / AppsFolder parsing name. Pure, so it is unit-tested.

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

/// What a dock item is expected to look like when running (lower-cased).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppIdentity {
    pub exe: Option<String>,
    pub aumids: Vec<String>,
}

impl AppIdentity {
    /// `None` for items that never have a window of their own (folders, scripts) or that cannot
    /// be identified.
    pub fn of(item: &Item, lookup: &Lookup<'_>) -> Option<Self> {
        let app = lookup.find(item);
        let mut id = match &item.target {
            Target::StoreApp { aumid } => Self { exe: None, aumids: vec![aumid.to_lowercase()] },
            Target::Win32App { path, .. } => {
                let mut id = Self::default();
                if looks_like_exe(path) {
                    id.exe = Some(path.to_lowercase());
                } else if !path.contains('\\') {
                    // Parsing names without a path are explicit AUMIDs (e.g. `Chrome`).
                    id.aumids.push(path.to_lowercase());
                }
                id
            }
            Target::Folder { .. } | Target::Script { .. } => return None,
        };
        if let Some(app) = app {
            id.merge_catalog(app);
        }
        (id.exe.is_some() || !id.aumids.is_empty()).then_some(id)
    }

    fn merge_catalog(&mut self, app: &CatalogApp) {
        if let Some(exe) = app.target.exe.as_deref().filter(|e| looks_like_exe(e)) {
            self.exe.get_or_insert_with(|| exe.to_lowercase());
        }
        let parsing = app.parsing_name();
        for aumid in app.target.aumid.iter().map(String::as_str).chain((!parsing.contains('\\')).then_some(parsing)) {
            let aumid = aumid.to_lowercase();
            if !self.aumids.contains(&aumid) {
                self.aumids.push(aumid);
            }
        }
    }

    pub fn matches(&self, window: &WindowIdentity) -> bool {
        let exe = matches!((&self.exe, &window.exe), (Some(a), Some(b)) if a == b);
        let aumid = window.aumid.as_ref().is_some_and(|w| self.aumids.iter().any(|a| a == w));
        exe || aumid
    }
}

/// An absolute executable path. Parsing names such as `{KNOWNFOLDERID}\App\App.exe` are not.
fn looks_like_exe(path: &str) -> bool {
    let absolute = path.as_bytes().get(1..3) == Some(b":\\");
    absolute && path.len() > 4 && path[path.len() - 4..].eq_ignore_ascii_case(".exe")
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
