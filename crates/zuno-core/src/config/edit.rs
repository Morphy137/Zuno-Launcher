//! Pure edits of pinned items and sets. The host calls these under its lock and saves after.

use std::{collections::BTreeMap, path::Path};

use super::{Config, Item, Pinned, Set, Target, WindowLayout};
use crate::catalog::model::{AppKind, CatalogApp};

impl Item {
    /// Pins by launch handle: Store apps by AUMID, classic apps by AppsFolder parsing name.
    pub fn from_app(app: &CatalogApp) -> Self {
        let target = match (app.kind, app.target.aumid.as_deref()) {
            (AppKind::Store, Some(aumid)) => Target::StoreApp { aumid: aumid.into() },
            _ => Target::Win32App { path: app.parsing_name().into(), args: None },
        };
        Self { id: app.id.clone(), name: app.name.clone(), target }
    }

    pub fn folder(path: &str) -> Self {
        Self {
            id: format!("folder:{}", path.to_lowercase()),
            name: file_label(path),
            target: Target::Folder { path: path.into() },
        }
    }

    pub fn script(path: &str) -> Self {
        Self {
            id: format!("script:{}", path.to_lowercase()),
            name: file_label(path),
            target: Target::Script { path: path.into() },
        }
    }
}

/// Last path component, or the whole path for a drive root such as `D:\`.
fn file_label(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    Path::new(trimmed).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

impl Config {
    pub fn set(&self, id: &str) -> Option<&Set> {
        self.sets.iter().find(|s| s.id == id)
    }

    fn set_mut(&mut self, id: &str) -> Option<&mut Set> {
        self.sets.iter_mut().find(|s| s.id == id)
    }

    pub fn is_pinned(&self, item_id: &str) -> bool {
        self.pinned.iter().any(|p| matches!(p, Pinned::Item(i) if i.id == item_id))
    }

    /// Appends to the Pinned grid. False when it is already pinned.
    pub fn pin(&mut self, item: Item) -> bool {
        if self.is_pinned(&item.id) {
            return false;
        }
        self.pinned.push(Pinned::Item(item));
        true
    }

    pub fn unpin(&mut self, item_id: &str) -> bool {
        let before = self.pinned.len();
        self.pinned.retain(|p| !matches!(p, Pinned::Item(i) if i.id == item_id));
        self.pinned.len() != before
    }

    /// Creates an empty set and pins it as a folder tile. Returns its id.
    pub fn create_set(&mut self, name: &str) -> String {
        let id = (1..)
            .map(|n| format!("set-{n}"))
            .find(|candidate| self.sets.iter().all(|s| &s.id != candidate))
            .expect("unbounded range");
        self.sets.push(Set { id: id.clone(), name: name.trim().to_string(), ..Set::default() });
        self.pinned.push(Pinned::Set { set_id: id.clone() });
        id
    }

    /// Blank names are ignored so a set never ends up unlabeled.
    pub fn rename_set(&mut self, set_id: &str, name: &str) -> bool {
        let name = name.trim();
        match self.set_mut(set_id) {
            Some(set) if !name.is_empty() => {
                set.name = name.into();
                true
            }
            _ => false,
        }
    }

    pub fn delete_set(&mut self, set_id: &str) -> bool {
        let before = self.sets.len();
        self.sets.retain(|s| s.id != set_id);
        self.pinned.retain(|p| !matches!(p, Pinned::Set { set_id: id } if id == set_id));
        self.sets.len() != before
    }

    /// False when the set does not exist or already holds the item.
    pub fn add_to_set(&mut self, set_id: &str, item: Item) -> bool {
        match self.set_mut(set_id) {
            Some(set) if set.items.iter().all(|i| i.id != item.id) => {
                set.items.push(item);
                true
            }
            _ => false,
        }
    }

    pub fn remove_from_set(&mut self, set_id: &str, item_id: &str) -> bool {
        self.set_mut(set_id).is_some_and(|set| {
            let before = set.items.len();
            set.items.retain(|i| i.id != item_id);
            set.layout.remove(item_id);
            set.items.len() != before
        })
    }

    /// Replaces the saved positions of a set with a fresh capture; ids that are not items of
    /// the set are dropped. False when the set does not exist.
    pub fn save_layout(&mut self, set_id: &str, layout: BTreeMap<String, WindowLayout>) -> bool {
        self.set_mut(set_id).is_some_and(|set| {
            set.layout = layout.into_iter().filter(|(id, _)| set.items.iter().any(|i| &i.id == id)).collect();
            true
        })
    }

    /// Forgets one item's position (`None`: every item's). True when something was removed.
    pub fn clear_layout(&mut self, set_id: &str, item_id: Option<&str>) -> bool {
        self.set_mut(set_id).is_some_and(|set| match item_id {
            Some(id) => set.layout.remove(id).is_some(),
            None => !std::mem::take(&mut set.layout).is_empty(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::model::{LinkTarget, SHELL_PREFIX};

    fn app(kind: AppKind, name: &str, aumid: Option<&str>, parsing: &str) -> CatalogApp {
        let target = LinkTarget { aumid: aumid.map(Into::into), exe: Some(parsing.into()), ..Default::default() };
        CatalogApp::new(name.into(), kind, target, format!("{SHELL_PREFIX}{parsing}"))
    }

    #[test]
    fn items_from_apps_keep_the_launch_handle() {
        let store = Item::from_app(&app(AppKind::Store, "Calc", Some("Calc_x!App"), "Calc_x!App"));
        assert_eq!(store.target, Target::StoreApp { aumid: "Calc_x!App".into() });
        let win32 = Item::from_app(&app(AppKind::Win32, "Code", None, r"{GUID}\Code\Code.exe"));
        assert_eq!(win32.target, Target::Win32App { path: r"{GUID}\Code\Code.exe".into(), args: None });
        assert_eq!(win32.id, r"win32:{guid}\code\code.exe");
    }

    #[test]
    fn folder_and_script_labels_come_from_the_path() {
        assert_eq!(Item::folder(r"C:\Work\Docs\").name, "Docs");
        assert_eq!(Item::folder(r"D:\").name, r"D:\");
        let script = Item::script(r"C:\bin\Dev-Up.ps1");
        assert_eq!((script.name.as_str(), script.id.as_str()), ("Dev-Up.ps1", r"script:c:\bin\dev-up.ps1"));
    }

    #[test]
    fn pin_and_unpin_without_duplicates() {
        let mut cfg = Config::default();
        assert!(cfg.pin(Item::folder(r"C:\a")));
        assert!(!cfg.pin(Item::folder(r"C:\A")));
        assert!(cfg.is_pinned(r"folder:c:\a"));
        assert!(cfg.unpin(r"folder:c:\a"));
        assert!(!cfg.unpin(r"folder:c:\a"));
        assert!(cfg.pinned.is_empty());
    }

    #[test]
    fn sets_are_created_pinned_renamed_and_deleted() {
        let mut cfg = Config::default();
        let dev = cfg.create_set("  Dev ");
        let work = cfg.create_set("Work");
        assert_eq!((dev.as_str(), work.as_str()), ("set-1", "set-2"));
        assert_eq!(cfg.set(&dev).unwrap().name, "Dev");
        assert_eq!(cfg.pinned.len(), 2);

        assert!(cfg.rename_set(&dev, " Dev tools "));
        assert!(!cfg.rename_set(&dev, "   "));
        assert!(!cfg.rename_set("missing", "x"));
        assert_eq!(cfg.set(&dev).unwrap().name, "Dev tools");

        assert!(cfg.delete_set(&dev));
        assert!(!cfg.delete_set(&dev));
        assert_eq!(cfg.pinned, [Pinned::Set { set_id: work.clone() }]);
        // Ids of deleted sets are reused, never colliding with live ones.
        assert_eq!(cfg.create_set("Again"), "set-1");
    }

    #[test]
    fn set_items_are_unique_and_removable() {
        let mut cfg = Config::default();
        let id = cfg.create_set("Dev");
        assert!(cfg.add_to_set(&id, Item::folder(r"C:\a")));
        assert!(!cfg.add_to_set(&id, Item::folder(r"C:\a")));
        assert!(!cfg.add_to_set("missing", Item::folder(r"C:\b")));
        assert!(cfg.add_to_set(&id, Item::script(r"C:\s.ps1")));
        assert!(cfg.remove_from_set(&id, r"folder:c:\a"));
        assert!(!cfg.remove_from_set(&id, r"folder:c:\a"));
        assert_eq!(cfg.set(&id).unwrap().items.len(), 1);
    }

    fn at(x: i32) -> WindowLayout {
        WindowLayout { monitor: "m".into(), dpi: 96, x, y: 0, width: 800, height: 600, maximized: false }
    }

    #[test]
    fn layouts_follow_the_set_items() {
        let mut cfg = Config::default();
        let id = cfg.create_set("Dev");
        cfg.add_to_set(&id, Item::folder(r"C:\a"));
        cfg.add_to_set(&id, Item::script(r"C:\s.ps1"));
        let capture = BTreeMap::from([
            (r"folder:c:\a".to_string(), at(1)),
            (r"script:c:\s.ps1".to_string(), at(2)),
            ("not-in-set".to_string(), at(3)),
        ]);
        assert!(cfg.save_layout(&id, capture));
        assert!(!cfg.save_layout("missing", BTreeMap::new()));
        assert_eq!(cfg.set(&id).unwrap().layout.len(), 2, "foreign ids are dropped");

        assert!(cfg.clear_layout(&id, Some(r"script:c:\s.ps1")));
        assert!(!cfg.clear_layout(&id, Some(r"script:c:\s.ps1")));
        // Removing an item forgets its position too.
        cfg.remove_from_set(&id, r"folder:c:\a");
        assert!(cfg.set(&id).unwrap().layout.is_empty());
        assert!(!cfg.clear_layout(&id, None));
    }
}
