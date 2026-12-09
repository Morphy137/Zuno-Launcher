//! "Recent" launches. History is state, not configuration, so it lives next to the catalog cache
//! (`%LOCALAPPDATA%\Zuno\recent.json`) and never travels with a config export.

use std::{collections::BTreeMap, fs};

use serde::{Deserialize, Serialize};

use crate::{config::Item, fsutil::write_atomic};

pub const MAX_RECENT: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub count: u32,
    pub last_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentLaunch {
    pub item: Item,
    /// Unix seconds.
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecentList {
    entries: Vec<RecentLaunch>,
    #[serde(default)]
    usage: BTreeMap<String, Usage>,
}

impl RecentList {
    pub fn entries(&self) -> &[RecentLaunch] {
        &self.entries
    }

    pub fn usage_of(&self, id: &str) -> Usage {
        if let Some(&usage) = self.usage.get(id) {
            return usage;
        }
        self.entries.iter().find(|e| e.item.id == id).map(|e| Usage { count: 1, last_at: e.at }).unwrap_or_default()
    }

    /// Moves `item` to the front, replacing an earlier launch of the same item.
    pub fn record(&mut self, item: &Item, at: u64) {
        self.entries.retain(|e| e.item.id != item.id);
        self.entries.insert(0, RecentLaunch { item: item.clone(), at });
        self.entries.truncate(MAX_RECENT);
        let stats = self.usage.entry(item.id.clone()).or_default();
        stats.count = stats.count.saturating_add(1);
        stats.last_at = at;
    }

    pub fn load(path: &std::path::Path) -> Self {
        fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Records a launch in the file at `path` and returns the list: read again under the shared
    /// file lock first, so launches another Zuno process recorded stay.
    pub fn record_in(path: &std::path::Path, item: &Item, at: u64) -> std::io::Result<Self> {
        let _lock = crate::fsutil::FileLock::acquire(path);
        let mut list = Self::load(path);
        list.record(item, at);
        list.save(path)?;
        Ok(list)
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        write_atomic(path, &serde_json::to_vec(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Target, fsutil::TempDir};

    fn item(id: &str) -> Item {
        Item { id: id.into(), name: id.into(), target: Target::Folder { path: id.into() } }
    }

    #[test]
    fn most_recent_first_without_duplicates() {
        let mut list = RecentList::default();
        for (i, id) in ["a", "b", "c", "a"].iter().enumerate() {
            list.record(&item(id), i as u64);
        }
        let ids: Vec<_> = list.entries().iter().map(|e| e.item.id.as_str()).collect();
        assert_eq!(ids, ["a", "c", "b"]);
        assert_eq!(list.entries()[0].at, 3);
    }

    #[test]
    fn history_is_capped() {
        let mut list = RecentList::default();
        for i in 0..MAX_RECENT + 5 {
            list.record(&item(&i.to_string()), i as u64);
        }
        assert_eq!(list.entries().len(), MAX_RECENT);
        assert_eq!(list.entries()[0].item.id, (MAX_RECENT + 4).to_string());
    }

    #[test]
    fn persists_and_tolerates_garbage() {
        let tmp = TempDir::new("recent");
        let path = tmp.0.join("recent.json");
        assert_eq!(RecentList::load(&path), RecentList::default());
        let mut list = RecentList::default();
        list.record(&item("a"), 1);
        list.save(&path).unwrap();
        assert_eq!(RecentList::load(&path), list);
        fs::write(&path, "{ nope").unwrap();
        assert_eq!(RecentList::load(&path), RecentList::default());

        let legacy = r#"{"entries":[{"item":{"id":"x","name":"x","target":{"kind":"folder","path":"x"}},"at":42}]}"#;
        fs::write(&path, legacy).unwrap();
        let loaded = RecentList::load(&path);
        assert_eq!(loaded.usage_of("x"), Usage { count: 1, last_at: 42 });
        assert_eq!(loaded.usage_of("missing"), Usage::default());
    }

    #[test]
    fn tracks_usage_counts_and_last_launch_across_persistence() {
        let tmp = TempDir::new("recent-usage");
        let path = tmp.0.join("recent.json");
        let mut list = RecentList::default();
        list.record(&item("a"), 10);
        list.record(&item("b"), 20);
        list.record(&item("a"), 30);
        assert_eq!(list.usage_of("a"), Usage { count: 2, last_at: 30 });
        assert_eq!(list.usage_of("b"), Usage { count: 1, last_at: 20 });
        list.save(&path).unwrap();
        let loaded = RecentList::load(&path);
        assert_eq!(loaded.usage_of("a"), Usage { count: 2, last_at: 30 });
    }
}
