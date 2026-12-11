//! What the dock shows, independent of the UI that draws it: its sections (the sets assigned to
//! the dock, or the pinned items), the active one with running state per app, the media session
//! and the two compact widgets (next renewal, running set). Built only while the dock is visible.

use serde::Serialize;

use crate::{
    catalog::{CatalogApp, lookup::Lookup},
    config::{Config, Item, Pinned, Set, Target, TooltipStyle},
    dock::media::MediaInfo,
    widgets::{self, Date, Widget, WidgetKind, games::GameReminders, zuno_actions},
    window::{
        identity::{AppIdentity, app_for_source},
        tracker::Tracker,
    },
};

/// Section id used when no set exists and the dock falls back to the pinned items.
pub const PINNED_SECTION: &str = "pinned";

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DockView {
    pub sections: Vec<SectionView>,
    pub active: usize,
    pub media: Option<MediaView>,
    /// Next subscription renewal (only when the hub shows the Subscriptions widget).
    pub renewal: Option<RenewalView>,
    /// A running set (only when the hub shows the Running sets widget).
    pub running_set: Option<RunningSetView>,
    /// The Focus countdown; the host fills it while a session is under way.
    pub focus: Option<FocusWell>,
    /// Game reminders (only when the hub shows that widget).
    pub games: Option<GameReminders>,
    pub animations: bool,
    /// How hovered controls show their label.
    pub tooltip: TooltipStyle,
    /// Resting on an app opens the rich card.
    pub rich_card: bool,
    /// The Zuno actions well (only when the widget is added).
    pub actions: Option<zuno_actions::View>,
}

impl DockView {
    pub fn section(&self) -> Option<&SectionView> {
        self.sections.get(self.active).or_else(|| self.sections.first())
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RenewalView {
    pub name: String,
    pub icon: Option<String>,
    /// Days until the renewal (0: today).
    pub days: i64,
    /// Elapsed part of the current cycle, 0..1.
    pub progress: f32,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunningSetView {
    pub name: String,
    pub open: usize,
    pub total: usize,
    /// The first items of the set, for its 2×2 folder.
    pub items: Vec<SetGlyph>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FocusWell {
    pub time: String,
    pub running: bool,
    pub scene: crate::focus::Scene,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetGlyph {
    pub kind: &'static str,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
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

#[derive(Clone, Debug, Serialize, PartialEq)]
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

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaView {
    pub title: String,
    pub artist: String,
    pub icon: Option<String>,
    /// Artwork generation ([`crate::dock::media::artwork`]); 0: none.
    pub art: u32,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
}

/// Sections in display order: `(id, name, is_set, items)`.
pub fn sections<'a>(config: &'a Config, pinned_name: &str) -> Vec<(String, String, bool, Vec<&'a Item>)> {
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

pub fn active_index(config: &Config, ids: &[String]) -> usize {
    config.dock.active_section.as_ref().and_then(|a| ids.iter().position(|id| id == a)).unwrap_or(0)
}

/// The set shown in the dock now (`None` for the pinned fallback).
pub fn active_set(config: &Config) -> Option<&Set> {
    let ids: Vec<String> = sections(config, "").into_iter().map(|s| s.0).collect();
    ids.get(active_index(config, &ids)).and_then(|id| config.set(id))
}

/// The set the running well shows: the dock's own set when it runs, else the first running one in
/// config order. `None` when the hub has no Running sets widget. `open_in` counts a set's items
/// with an open window.
pub fn running_set(config: &Config, open_in: impl Fn(&Set) -> usize) -> Option<(Set, usize)> {
    if !widgets::shows(&config.widgets, WidgetKind::RunningSets) {
        return None;
    }
    let active_id = active_set(config).map(|s| s.id.as_str());
    let mut running: Vec<_> = config.sets.iter().map(|set| (set, open_in(set))).filter(|(_, open)| *open > 0).collect();
    running.sort_by_key(|(set, _)| Some(set.id.as_str()) != active_id);
    running.into_iter().next().map(|(set, open)| (set.clone(), open))
}

/// Everything the view is built from. Counting open set items can wait on other threads, so the
/// host computes `active_open` and `running` before it borrows the config.
pub struct Inputs<'a> {
    pub config: &'a Config,
    pub apps: &'a [CatalogApp],
    /// Localized name of the pinned fallback section.
    pub pinned_name: &'a str,
    pub tracker: &'a Tracker,
    pub foreground: isize,
    pub media: Option<&'a MediaInfo>,
    pub animations: bool,
    /// Open items of the active set.
    pub active_open: usize,
    /// From [`running_set`].
    pub running: Option<(Set, usize)>,
    pub today: Date,
}

pub fn build(input: Inputs<'_>) -> DockView {
    let Inputs { config, apps, pinned_name, tracker, foreground, media, animations, active_open, running, today } =
        input;
    let lookup = Lookup::new(apps);
    let raw = sections(config, pinned_name);
    let ids: Vec<String> = raw.iter().map(|s| s.0.clone()).collect();
    let active = active_index(config, &ids);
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
                    DockItem {
                        id: item.id.clone(),
                        name: item.name.clone(),
                        kind: kind_of(item),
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
        icon: app_for_source(apps, &m.source).and_then(|a| a.icon.clone()),
        art: m.art,
        playing: m.playing,
        can_previous: m.can_previous,
        can_next: m.can_next,
    });
    let running_set = running.map(|(set, open)| RunningSetView {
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
    DockView {
        sections,
        active,
        media,
        renewal: renewal(config, apps, today),
        running_set,
        focus: None,
        games: config.game_reminders().cloned(),
        animations,
        tooltip: config.dock.tooltip_style,
        rich_card: config.dock.rich_card,
        actions: config
            .zuno_actions()
            .map(|settings| zuno_actions::View { settings: settings.clone(), state: zuno_actions::State::of(config) }),
    }
}

pub fn kind_of(item: &Item) -> &'static str {
    match item.target {
        Target::StoreApp { .. } | Target::Win32App { .. } => "app",
        Target::Folder { .. } => "folder",
        Target::Script { .. } => "script",
    }
}

/// The nearest subscription renewal, when the hub shows the Subscriptions widget.
fn renewal(config: &Config, apps: &[CatalogApp], today: Date) -> Option<RenewalView> {
    let entries = config.widgets.iter().find_map(|w| match w {
        Widget::Subscriptions { entries } => Some(entries),
        _ => None,
    })?;
    let next = entries.iter().min_by_key(|e| (e.days_until(today), e.name.to_lowercase()))?;
    let icon = next.app.as_ref().and_then(|id| apps.iter().find(|a| &a.id == id)).and_then(|a| a.icon.clone());
    Some(RenewalView {
        name: next.name.clone(),
        icon,
        days: next.days_until(today),
        progress: next.cycle_progress(today),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Item,
        widgets::{Repeat, Subscription},
    };

    fn item(id: &str) -> Item {
        Item { id: id.into(), name: id.to_uppercase(), target: Target::Folder { path: format!(r"C:\{id}") } }
    }

    fn set(id: &str, items: &[&str]) -> Set {
        Set {
            id: id.into(),
            name: id.into(),
            items: items.iter().map(|i| item(i)).collect(),
            layout: Default::default(),
        }
    }

    fn inputs<'a>(config: &'a Config, tracker: &'a Tracker) -> Inputs<'a> {
        Inputs {
            config,
            apps: &[],
            pinned_name: "Pinned",
            tracker,
            foreground: 0,
            media: None,
            animations: true,
            active_open: 0,
            running: None,
            today: Date::new(2026, 12, 8).unwrap(),
        }
    }

    #[test]
    fn falls_back_to_pinned_items_without_sets() {
        let config = Config { pinned: vec![Pinned::Item(item("a"))], sets: vec![], ..Config::default() };
        let tracker = Tracker::default();
        let view = build(inputs(&config, &tracker));
        assert_eq!(view.sections.len(), 1);
        assert_eq!(view.sections[0].id, PINNED_SECTION);
        assert_eq!(view.sections[0].name, "Pinned");
        assert!(!view.sections[0].is_set);
        assert_eq!(view.section().unwrap().items[0].kind, "folder");
    }

    #[test]
    fn dock_sections_follow_the_config_and_remember_the_active_one() {
        let mut config = Config { sets: vec![set("a", &["x"]), set("b", &["y", "z"])], ..Config::default() };
        config.dock.sections = Some(vec!["b".into(), "missing".into(), "a".into()]);
        config.dock.active_section = Some("a".into());
        let tracker = Tracker::default();
        let view = build(inputs(&config, &tracker));
        let ids: Vec<_> = view.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(view.active, 1);
        assert_eq!(active_set(&config).unwrap().id, "a");
    }

    #[test]
    fn running_set_prefers_the_docks_own_set() {
        let mut config = Config { sets: vec![set("a", &["x"]), set("b", &["y"])], ..Config::default() };
        config.dock.active_section = Some("b".into());
        let picked = running_set(&config, |_| 1).unwrap();
        assert_eq!(picked.0.id, "b");
        assert!(running_set(&config, |_| 0).is_none());
        config.widgets.retain(|w| w.kind() != WidgetKind::RunningSets);
        assert!(running_set(&config, |_| 1).is_none());
    }

    #[test]
    fn renewal_shows_the_nearest_subscription() {
        let sub = |id: &str, date: &str| Subscription {
            id: id.into(),
            name: id.into(),
            app: None,
            date: Date::parse(date).unwrap(),
            repeat: Repeat::Monthly,
        };
        let mut config = Config::default();
        for w in &mut config.widgets {
            if let Widget::Subscriptions { entries } = w {
                *entries = vec![sub("far", "2026-12-30"), sub("near", "2026-12-10")];
            }
        }
        let tracker = Tracker::default();
        let view = build(inputs(&config, &tracker));
        let renewal = view.renewal.unwrap();
        assert_eq!((renewal.name.as_str(), renewal.days), ("near", 2));
        assert!((0.0..=1.0).contains(&renewal.progress));
    }
}
