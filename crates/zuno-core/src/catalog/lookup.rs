//! Resolves config items to catalog entries (for icons and "app missing" detection).

use std::collections::HashMap;

use super::model::CatalogApp;
use crate::config::{Item, Target};

pub struct Lookup<'a> {
    by_id: HashMap<&'a str, &'a CatalogApp>,
    by_parsing_name: HashMap<String, &'a CatalogApp>,
}

impl<'a> Lookup<'a> {
    pub fn new(apps: &'a [CatalogApp]) -> Self {
        Self {
            by_id: apps.iter().map(|a| (a.id.as_str(), a)).collect(),
            by_parsing_name: apps.iter().map(|a| (a.parsing_name().to_lowercase(), a)).collect(),
        }
    }

    /// Exact id first; then the launch handle, which survives an import from another PC where
    /// the id (built from the exe path) differs but the AppsFolder parsing name does not.
    pub fn find(&self, item: &Item) -> Option<&'a CatalogApp> {
        if let Some(app) = self.by_id.get(item.id.as_str()) {
            return Some(app);
        }
        let handle = match &item.target {
            Target::StoreApp { aumid } => aumid,
            Target::Win32App { path, .. } => path,
            Target::Folder { .. } | Target::Script { .. } => return None,
        };
        self.by_parsing_name.get(&handle.to_lowercase()).copied()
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
}
