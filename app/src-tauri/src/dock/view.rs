//! What the dock page renders: its sections (the sets assigned to the dock), the active one with
//! running state per app, and the media session.

use serde::Serialize;
use zuno_core::{
    catalog::lookup::Lookup,
    config::{Config, Item, Pinned, Target, TooltipStyle},
    dock::media::MediaInfo,
    widgets::{self, Widget},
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
    /// Next subscription renewal (only when the hub shows the Subscriptions widget).
    pub renewal: Option<RenewalView>,
    /// A running set (only when the hub shows the Running sets widget).
    pub running_set: Option<RunningSetView>,
    pub animations: bool,
    /// How hovered controls show their label.
    pub tooltip: TooltipStyle,
    /// Resting on an app opens the rich card.
    pub rich_card: bool,
}

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RenewalView {
    pub name: String,
    pub icon: Option<String>,
    /// Days until the renewal (0: today).
    pub days: i64,
    /// Elapsed part of the current cycle, 0..1.
    pub progress: f32,
}

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunningSetView {
    pub name: String,
    pub open: usize,
    pub total: usize,
    /// The first items of the set, for its 2×2 folder.
    pub items: Vec<SetGlyph>,
}

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetGlyph {
    pub kind: &'static str,
    pub icon: Option<String>,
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
    /// Artwork generation served at `zuno-icon/media-art/<art>` (0: none).
    pub art: u32,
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
    let (active_set, sets, wants_running) = {
        let inner = state.lock();
        let ids: Vec<String> = sections(&inner, &pinned_name).into_iter().map(|s| s.0).collect();
        let active = ids.get(active_index(&inner, &ids)).and_then(|id| inner.config.set(id).cloned());
        (active, inner.config.sets.clone(), crate::widgets::wants_running_sets(&inner.config))
    };
    let windows = tracker.windows();
    let open_in = |set: &zuno_core::config::Set| crate::sets::open_items(state, set, &windows).iter().flatten().count();
    let active_open = active_set.as_ref().map_or(0, open_in);
    let running_set = wants_running.then(|| {
        let active_id = active_set.as_ref().map(|s| s.id.as_str());
        let mut running: Vec<_> = sets.iter().map(|set| (set, open_in(set))).filter(|(_, open)| *open > 0).collect();
        // The dock's own set first, then the others in config order.
        running.sort_by_key(|(set, _)| Some(set.id.as_str()) != active_id);
        running.into_iter().next().map(|(set, open)| (set.clone(), open))
    });
    let running_set = running_set.flatten();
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
                    let kind = kind_of(item);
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
        art: m.art,
        playing: m.playing,
        can_previous: m.can_previous,
        can_next: m.can_next,
    });
    let renewal = renewal(&inner);
    let running_set = running_set.map(|(set, open)| RunningSetView {
        name: set.name.clone(),
        open,
        total: set.items.len(),
        items: set
            .items
            .iter()
            .take(4)
            .map(|item| SetGlyph { kind: kind_of(item), icon: lookup.find(item).and_then(|a| a.icon.clone()) })
            .collect(),
    });
    let (tooltip, rich_card) = (inner.config.dock.tooltip_style, inner.config.dock.rich_card);
    DockView { sections, active, media, renewal, running_set, animations, tooltip, rich_card }
}

fn kind_of(item: &Item) -> &'static str {
    match item.target {
        Target::StoreApp { .. } | Target::Win32App { .. } => "app",
        Target::Folder { .. } => "folder",
        Target::Script { .. } => "script",
    }
}

/// The nearest subscription renewal, when the hub shows the Subscriptions widget.
fn renewal(inner: &Inner) -> Option<RenewalView> {
    let today = widgets::today();
    let entries = inner.config.widgets.iter().find_map(|w| match w {
        Widget::Subscriptions { entries } => Some(entries),
        _ => None,
    })?;
    let next = entries.iter().min_by_key(|e| (e.days_until(today), e.name.to_lowercase()))?;
    let icon = next.app.as_ref().and_then(|id| inner.apps.iter().find(|a| &a.id == id)).and_then(|a| a.icon.clone());
    Some(RenewalView {
        name: next.name.clone(),
        icon,
        days: next.days_until(today),
        progress: next.cycle_progress(today),
    })
}
