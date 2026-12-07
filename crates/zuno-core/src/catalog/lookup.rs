//! Resolves config items to catalog entries (for icons and "app missing" detection).

use std::collections::HashMap;

use super::model::CatalogApp;
use crate::config::{Item, Target};

pub struct Lookup<'a> {
    by_id: HashMap<&'a str, &'a CatalogApp>,
    by_parsing_name: HashMap<String, &'a CatalogApp>,
    /// Lower-cased exe path; an entry without arguments wins over shortcuts that pass some.
    by_exe: HashMap<String, &'a CatalogApp>,
}

impl<'a> Lookup<'a> {
    pub fn new(apps: &'a [CatalogApp]) -> Self {
        let mut by_exe: HashMap<String, &'a CatalogApp> = HashMap::new();
        for app in apps {
            let Some(exe) = &app.target.exe else { continue };
            let slot = by_exe.entry(exe.to_lowercase()).or_insert(app);
            if slot.target.args.is_some() && app.target.args.is_none() {
                *slot = app;
            }
        }
        Self {
            by_id: apps.iter().map(|a| (a.id.as_str(), a)).collect(),
            by_parsing_name: apps.iter().map(|a| (a.parsing_name().to_lowercase(), a)).collect(),
            by_exe,
        }
    }

    /// Exact id first; then the launch handle, which survives an import from another PC where
    /// the id (built from the exe path) differs but the AppsFolder parsing name does not; then,
    /// for an item that points at an exe by path, the catalog entry of that exe.
    pub fn find(&self, item: &Item) -> Option<&'a CatalogApp> {
        if let Some(app) = self.by_id.get(item.id.as_str()) {
            return Some(app);
        }
        let (handle, exe) = match &item.target {
            Target::StoreApp { aumid } => (aumid.to_lowercase(), false),
            Target::Win32App { path, .. } => (path.to_lowercase(), true),
            Target::Folder { .. } | Target::Script { .. } => return None,
        };
        self.by_parsing_name.get(&handle).or_else(|| exe.then(|| self.by_exe.get(&handle)).flatten()).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::model::{AppKind, LinkTarget, SHELL_PREFIX};

    fn app(parsing: &str) -> CatalogApp {
        let target = LinkTarget { exe: Some(parsing.into()), ..Default::default() };
        CatalogApp::new(parsing.into(), AppKind::Win32, target, format!("{SHELL_PREFIX}{parsing}"))
    }

    #[test]
    fn finds_by_id_then_by_launch_handle() {
        let apps = vec![app(r"{GUID}\Code\Code.exe")];
        let lookup = Lookup::new(&apps);
        let same_pc = Item::from_app(&apps[0]);
        assert!(lookup.find(&same_pc).is_some());

        let imported = Item {
            id: r"win32:e:\other\code.exe".into(),
            name: "Code".into(),
            target: Target::Win32App { path: r"{guid}\code\code.exe".into(), args: None },
        };
        assert!(lookup.find(&imported).is_some());
        assert!(lookup.find(&Item::folder(r"C:\x")).is_none());
    }

    #[test]
    fn finds_an_exe_path_item_by_its_exe() {
        let exe = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let with_args = LinkTarget { exe: Some(exe.into()), args: Some("--profile".into()), ..Default::default() };
        let plain = LinkTarget { exe: Some(exe.into()), aumid: Some("Chrome".into()), ..Default::default() };
        let apps = vec![
            CatalogApp::new("Chrome profile".into(), AppKind::Win32, with_args, format!("{SHELL_PREFIX}Profile")),
            CatalogApp::new("Google Chrome".into(), AppKind::Win32, plain, format!("{SHELL_PREFIX}Chrome")),
        ];
        let lookup = Lookup::new(&apps);
        let item = Item {
            id: "chrome".into(),
            name: "Chrome".into(),
            target: Target::Win32App { path: exe.to_uppercase(), args: None },
        };
        assert_eq!(lookup.find(&item).map(|a| a.name.as_str()), Some("Google Chrome"));
    }
}
