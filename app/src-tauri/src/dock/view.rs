//! What the dock page renders: its sections (the sets assigned to the dock), the active one with
//! running state per app, and the media session.

use serde::Serialize;
use zuno_core::{
    catalog::lookup::Lookup,
    config::{Config, Item, Pinned, Target},
    dock::media::MediaInfo,
    window::identity::{AppIdentity, app_for_source},
};

use crate::running::Tracker;
use crate::state::{AppState, Inner};

/// Section id used when no set exists and the dock falls back to the pinned items.
pub const PINNED_SECTION: &str = "pinned";

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DockView {
    pub sections: Vec<SectionView>,
    pub active: usize,
    pub media: Option<MediaView>,
    pub animations: bool,
}

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SectionView {
    pub id: String,
    pub name: String,
    /// Launchable as a whole ("Launch set"); false for the pinned fallback.
    pub is_set: bool,
    pub items: Vec<DockItem>,
    /// Items with an open window (a set is running when this is not 0); only for the active
    /// section.
    pub open: usize,
}

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DockItem {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub icon: Option<String>,
    pub running: bool,
    /// Its window is the foreground window.
    pub active: bool,
}

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaView {
    pub title: String,
    pub artist: String,
    pub icon: Option<String>,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
}

/// Sections in display order: `(id, name, is_set, items)`.
pub fn sections<'a>(inner: &'a Inner, pinned_name: &str) -> Vec<(String, String, bool, Vec<&'a Item>)> {
    let config: &Config = &inner.config;
    let sets: Vec<_> = match &config.dock.sections {
        Some(ids) => ids.iter().filter_map(|id| config.set(id)).collect(),
        None => config.sets.iter().collect(),
    };
    if sets.is_empty() {
        let items = config
            .pinned
            .iter()
            .filter_map(|p| match p {
                Pinned::Item(item) => Some(item),
                Pinned::Set { .. } => None,
            })
            .collect();
        return vec![(PINNED_SECTION.into(), pinned_name.into(), false, items)];
    }
    sets.into_iter().map(|s| (s.id.clone(), s.name.clone(), true, s.items.iter().collect())).collect()
}

pub fn active_index(inner: &Inner, ids: &[String]) -> usize {
    inner.config.dock.active_section.as_ref().and_then(|a| ids.iter().position(|id| id == a)).unwrap_or(0)
}

pub fn build(
    state: &AppState,
    tracker: &Tracker,
    foreground: isize,
    media: Option<&MediaInfo>,
    animations: bool,
) -> DockView {
    let pinned_name = state.text("section.pinned");
    // Before the config lock below: matching reads it too.
    let active_set = {
        let inner = state.lock();
        let ids: Vec<String> = sections(&inner, &pinned_name).into_iter().map(|s| s.0).collect();
        ids.get(active_index(&inner, &ids)).and_then(|id| inner.config.set(id).cloned())
    };
    let active_open =
        active_set.map_or(0, |set| crate::sets::open_items(state, &set, &tracker.windows()).iter().flatten().count());
    let inner = state.lock();
    let lookup = Lookup::new(&inner.apps);
    let raw = sections(&inner, &pinned_name);
    let ids: Vec<String> = raw.iter().map(|s| s.0.clone()).collect();
    let active = active_index(&inner, &ids);
    let foreground_app = tracker.identity(foreground);
    let sections = raw
        .into_iter()
        .enumerate()
        .map(|(i, (id, name, is_set, items))| SectionView {
            id,
            name,
            is_set,
            open: if i == active && is_set { active_open } else { 0 },
            items: items
                .into_iter()
                .map(|item| {
                    let app = lookup.find(item);
                    // Running state is only computed for the visible section.
                    let identity = (i == active).then(|| AppIdentity::of(item, &lookup)).flatten();
                    let running = identity.as_ref().is_some_and(|id| tracker.window_of(id).is_some());
                    let active = identity.as_ref().zip(foreground_app).is_some_and(|(id, w)| id.matches(w));
                    let kind = match item.target {
                        Target::StoreApp { .. } | Target::Win32App { .. } => "app",
                        Target::Folder { .. } => "folder",
                        Target::Script { .. } => "script",
                    };
                    DockItem {
                        id: item.id.clone(),
                        name: item.name.clone(),
                        kind,
                        icon: app.and_then(|a| a.icon.clone()),
                        running: running || active,
                        active,
                    }
                })
                .collect(),
        })
        .collect();
    let media = media.map(|m| MediaView {
        title: m.title.clone(),
        artist: m.artist.clone(),
        icon: app_for_source(&inner.apps, &m.source).and_then(|a| a.icon.clone()),
        playing: m.playing,
        can_previous: m.can_previous,
        can_next: m.can_next,
    });
    DockView { sections, active, media, animations }
}
