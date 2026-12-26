//! The hub's view model: pinned grid with sets as folders, sets with their saved layout, Recent, All apps, hidden apps,
//! the widgets panel, the search ranking and the set picker's ranking.

use std::{collections::HashSet, path::Path};

use serde::Serialize;

use crate::{
    catalog::{CatalogApp, lookup::Lookup},
    config::{Config, Item, Pinned, Set, Target},
    placement::layout::Display,
    rates::Rates,
    recent::RecentList,
    widgets::{
        AgentUsageSettings, Date, DiscordSettings, GithubSettings, Widget, WidgetKind, games::GameReminders, subs,
        zuno_actions,
    },
};

/// Mini icons shown on a set tile (2×2).
pub const SET_PREVIEW: usize = 4;
/// Rows the set picker lists at most.
pub const PICKER_LIMIT: usize = 80;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubModel {
    pub pinned: Vec<PinnedView>,
    pub sets: Vec<SetView>,
    pub recent: Vec<RecentView>,
    /// Catalog apps minus the hidden ones, A–Z as the catalog stores them.
    pub apps: Vec<AppView>,
    /// Apps hidden from All apps and search (Settings › Apps).
    pub hidden: Vec<AppView>,
    pub catalog_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    App,
    Folder,
    Script,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    pub id: String,
    pub name: String,
    pub kind: ItemKind,
    /// Icon file stem in the catalog icon cache.
    pub icon: Option<String>,
    /// The app is no longer installed, or the folder/script is gone.
    pub missing: bool,
    pub launch_count: u32,
    pub last_used_at: u64,
}

/// A launched item and when (Unix seconds).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RecentView {
    #[serde(flatten)]
    pub item: ItemView,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PinnedView {
    Item {
        item: ItemView,
    },
    #[serde(rename_all = "camelCase")]
    Set {
        set_id: String,
        name: String,
        count: usize,
        preview: Vec<ItemView>,
    },
}

impl PinnedView {
    /// The key `Config::move_pinned` takes: an item id or `set:<id>`.
    pub fn key(&self) -> String {
        match self {
            Self::Item { item } => item.id.clone(),
            Self::Set { set_id, .. } => format!("set:{set_id}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetView {
    pub id: String,
    pub name: String,
    pub items: Vec<ItemView>,
    /// Saved positions, by item.
    pub layout: Vec<ItemLayoutView>,
    /// Distinct monitors the saved layout uses.
    pub layout_monitors: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemLayoutView {
    pub item_id: String,
    /// 1-based number of the saved monitor among the connected ones (primary first); `None`
    /// when it is not connected (the primary one is used).
    pub monitor: Option<usize>,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub pinned: bool,
    pub launch_count: u32,
    pub last_used_at: u64,
}

impl AppView {
    pub fn as_item(&self) -> ItemView {
        ItemView {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: ItemKind::App,
            icon: self.icon.clone(),
            missing: false,
            launch_count: self.launch_count,
            last_used_at: self.last_used_at,
        }
    }
}

/// Builds the hub's data. `displays` (connected monitors, primary first) number the saved
/// layout monitors.
pub fn build(config: &Config, apps: &[CatalogApp], recent: &RecentList, displays: &[Display]) -> HubModel {
    let lookup = Lookup::new(apps);
    let catalog_ready = !apps.is_empty();
    let view = |item: &Item| item_view(item, &lookup, recent, catalog_ready);
    let sets: Vec<SetView> = config
        .sets
        .iter()
        .map(|s| SetView {
            id: s.id.clone(),
            name: s.name.clone(),
            items: s.items.iter().map(view).collect(),
            layout: s
                .layout
                .iter()
                .map(|(item_id, l)| ItemLayoutView {
                    item_id: item_id.clone(),
                    monitor: displays.iter().position(|d| d.id.eq_ignore_ascii_case(&l.monitor)).map(|i| i + 1),
                    width: l.width,
                    height: l.height,
                    maximized: l.maximized,
                })
                .collect(),
            layout_monitors: s.layout.values().map(|l| l.monitor.to_lowercase()).collect::<HashSet<_>>().len(),
        })
        .collect();
    let app_view = |a: &CatalogApp| {
        let usage = recent.usage_of(&a.id);
        AppView {
            id: a.id.clone(),
            name: a.name.clone(),
            icon: a.icon.clone(),
            pinned: config.is_pinned(&a.id),
            launch_count: usage.count,
            last_used_at: usage.last_at,
        }
    };
    let pinned = config
        .pinned
        .iter()
        .filter_map(|p| match p {
            Pinned::Item(item) => Some(PinnedView::Item { item: view(item) }),
            Pinned::Set { set_id } => {
                let set = sets.iter().find(|s| &s.id == set_id)?;
                Some(PinnedView::Set {
                    set_id: set.id.clone(),
                    name: set.name.clone(),
                    count: set.items.len(),
                    preview: set.items.iter().take(SET_PREVIEW).cloned().collect(),
                })
            }
        })
        .collect();
    HubModel {
        pinned,
        sets,
        recent: recent.entries().iter().map(|r| RecentView { item: view(&r.item), at: r.at }).collect(),
        apps: apps.iter().filter(|a| !config.is_hidden(&a.id)).map(app_view).collect(),
        hidden: config
            .hidden_apps
            .iter()
            .map(|id| match apps.iter().find(|a| &a.id == id) {
                Some(app) => app_view(app),
                // Uninstalled since it was hidden: still listed so it can be unhidden.
                None => AppView {
                    id: id.clone(),
                    name: id.rsplit(['\\', '!', ':']).next().unwrap_or(id).to_string(),
                    icon: None,
                    pinned: false,
                    launch_count: 0,
                    last_used_at: 0,
                },
            })
            .collect(),
        catalog_ready,
    }
}

pub fn item_view(item: &Item, lookup: &Lookup<'_>, recent: &RecentList, catalog_ready: bool) -> ItemView {
    let (kind, icon, missing) = match &item.target {
        Target::StoreApp { .. } | Target::Win32App { .. } => {
            let app = lookup.find(item);
            (ItemKind::App, app.and_then(|a| a.icon.clone()), catalog_ready && app.is_none())
        }
        Target::Folder { path } => (ItemKind::Folder, None, !Path::new(path).is_dir()),
        Target::Script { path } => (ItemKind::Script, None, !Path::new(path).is_file()),
    };
    let usage = recent.usage_of(&item.id);
    ItemView {
        id: item.id.clone(),
        name: item.name.clone(),
        kind,
        icon,
        missing,
        launch_count: usage.count,
        last_used_at: usage.last_at,
    }
}

// ---- Search ----------------------------------------------------------------------------------

/// One search result: a pinned set or an item (pinned or from the catalog).
#[derive(Clone, Debug, PartialEq)]
pub enum SearchResult {
    Set { set_id: String, name: String, count: usize, preview: Vec<ItemView> },
    Item(ItemView),
}

impl SearchResult {
    pub fn key(&self) -> String {
        match self {
            Self::Set { set_id, .. } => format!("set:{set_id}"),
            Self::Item(item) => item.id.clone(),
        }
    }
}

/// Pinned sets and items, then catalog apps, whose name contains `query` (case-insensitive),
/// ranked by launch count, then last use, then a name that starts with the query, then pinned,
/// then A–Z. Hidden apps never show. Empty for a blank query.
pub fn search(model: &HubModel, query: &str) -> Vec<SearchResult> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let hidden: HashSet<&str> = model.hidden.iter().map(|a| a.id.as_str()).collect();
    struct Ranked {
        result: SearchResult,
        launch_count: u32,
        last_used_at: u64,
        starts_with: bool,
        pinned: bool,
        name: String,
    }
    let mut ranked = Vec::new();
    let mut seen = HashSet::new();
    for p in &model.pinned {
        match p {
            PinnedView::Set { set_id, name, count, preview } => {
                let lower = name.to_lowercase();
                if lower.contains(&needle) {
                    ranked.push(Ranked {
                        result: SearchResult::Set {
                            set_id: set_id.clone(),
                            name: name.clone(),
                            count: *count,
                            preview: preview.clone(),
                        },
                        launch_count: 0,
                        last_used_at: 0,
                        starts_with: lower.starts_with(&needle),
                        pinned: true,
                        name: lower,
                    });
                }
            }
            PinnedView::Item { item } => {
                let lower = item.name.to_lowercase();
                if !hidden.contains(item.id.as_str()) && lower.contains(&needle) {
                    seen.insert(item.id.clone());
                    ranked.push(Ranked {
                        result: SearchResult::Item(item.clone()),
                        launch_count: item.launch_count,
                        last_used_at: item.last_used_at,
                        starts_with: lower.starts_with(&needle),
                        pinned: true,
                        name: lower,
                    });
                }
            }
        }
    }
    for app in &model.apps {
        let lower = app.name.to_lowercase();
        if !seen.contains(&app.id) && lower.contains(&needle) {
            ranked.push(Ranked {
                result: SearchResult::Item(app.as_item()),
                launch_count: app.launch_count,
                last_used_at: app.last_used_at,
                starts_with: lower.starts_with(&needle),
                pinned: app.pinned,
                name: lower,
            });
        }
    }
    ranked.sort_by(|a, b| {
        b.launch_count
            .cmp(&a.launch_count)
            .then(b.last_used_at.cmp(&a.last_used_at))
            .then(b.starts_with.cmp(&a.starts_with))
            .then(b.pinned.cmp(&a.pinned))
            .then_with(|| a.name.cmp(&b.name))
    });
    ranked.into_iter().map(|r| r.result).collect()
}

/// Apps the set picker offers: not in the set yet, matching `query`, most used and most recent
/// first, at most [`PICKER_LIMIT`].
pub fn picker_candidates<'a>(apps: &'a [AppView], in_set: &[ItemView], query: &str) -> Vec<&'a AppView> {
    let q = query.trim().to_lowercase();
    let taken: HashSet<&str> = in_set.iter().map(|i| i.id.as_str()).collect();
    let mut list: Vec<&AppView> =
        apps.iter().filter(|a| !taken.contains(a.id.as_str()) && a.name.to_lowercase().contains(&q)).collect();
    list.sort_by(|a, b| {
        let starts = |x: &AppView| !q.is_empty() && x.name.to_lowercase().starts_with(&q);
        b.launch_count
            .cmp(&a.launch_count)
            .then(b.last_used_at.cmp(&a.last_used_at))
            .then(starts(b).cmp(&starts(a)))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    list.truncate(PICKER_LIMIT);
    list
}

// ---- Relative time ---------------------------------------------------------------------------

/// The i18n key and count of "10 min ago" / "Yesterday" for something `elapsed` seconds ago
/// (`relativeTime` in `app/src/lib/time.ts`).
pub fn relative_time(elapsed: u64) -> (&'static str, u64) {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    match elapsed {
        e if e < MINUTE => ("time.now", 0),
        e if e < HOUR => ("time.minutes", e / MINUTE),
        e if e < DAY => ("time.hours", e / HOUR),
        e if e < 2 * DAY => ("time.yesterday", 1),
        e => ("time.days", e / DAY),
    }
}

// ---- Widgets ---------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningSetView {
    pub set_id: String,
    pub name: String,
    /// Every item of the set, in its order.
    pub apps: Vec<SetAppView>,
    /// Monitors the open windows are on.
    pub monitors: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetAppView {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub icon: Option<String>,
    /// Its open window.
    pub window: Option<isize>,
}

impl RunningSetView {
    /// `windows`: each item's open window, in the set's order.
    pub fn new(set: &Set, windows: &[Option<isize>], monitors: usize, lookup: &Lookup<'_>) -> Self {
        let apps = set
            .items
            .iter()
            .zip(windows.iter().copied().chain(std::iter::repeat(None)))
            .map(|(item, window)| SetAppView {
                id: item.id.clone(),
                name: item.name.clone(),
                kind: crate::dock::view::kind_of(item),
                icon: lookup.find(item).and_then(|a| a.icon.clone()),
                window,
            })
            .collect();
        Self { set_id: set.id.clone(), name: set.name.clone(), apps, monitors }
    }

    pub fn open(&self) -> impl Iterator<Item = &SetAppView> {
        self.apps.iter().filter(|a| a.window.is_some())
    }

    /// The names of its open apps, the first `limit` of them.
    pub fn open_names(&self, limit: usize) -> String {
        let mut names: Vec<&str> = self.open().take(limit).map(|a| a.name.as_str()).collect();
        if self.open().nth(limit).is_some() {
            names.push("…");
        }
        names.join(", ")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WidgetView {
    Media,
    RunningSets {
        sets: Vec<RunningSetView>,
    },
    /// Computed when the view is built (on every show), so the days recount without a timer.
    Subscriptions {
        data: Box<subs::Data>,
    },
    /// The usage data is live (read by the app); the view carries what shapes it.
    AgentUsage {
        settings: AgentUsageSettings,
    },
    /// Live readings do not travel with the view: the app samples them while the widget shows.
    OpenApps,
    /// The timer itself is live state of the app.
    Focus,
    /// The stored model: what shows is computed from the clock when a surface draws.
    GameReminders {
        data: GameReminders,
    },
    ZunoActions(Box<zuno_actions::View>),
    /// Sessions and requests are live state of the app; the view carries what shapes them.
    Agents {
        settings: crate::widgets::AgentsSettings,
    },
    /// The notices are live state of the app; the view carries what shapes them.
    Discord {
        settings: DiscordSettings,
    },
    /// Live data is read by the app while the widget is placed; the view carries what shapes it.
    Github {
        settings: GithubSettings,
    },
}

impl WidgetView {
    pub fn kind(&self) -> WidgetKind {
        match self {
            Self::Media => WidgetKind::Media,
            Self::RunningSets { .. } => WidgetKind::RunningSets,
            Self::Subscriptions { .. } => WidgetKind::Subscriptions,
            Self::AgentUsage { .. } => WidgetKind::AgentUsage,
            Self::OpenApps => WidgetKind::OpenApps,
            Self::Focus => WidgetKind::Focus,
            Self::GameReminders { .. } => WidgetKind::GameReminders,
            Self::ZunoActions(_) => WidgetKind::ZunoActions,
            Self::Agents { .. } => WidgetKind::Agents,
            Self::Discord { .. } => WidgetKind::Discord,
            Self::Github { .. } => WidgetKind::Github,
        }
    }
}

/// Widget views of the panel, in order (desktop widgets are not in it), subscriptions sorted by
/// the nearest renewal. `running` is computed by the host (window detection), only while the
/// Running sets widget shows.
pub fn widget_views(
    config: &Config,
    apps: &[CatalogApp],
    running: &[RunningSetView],
    today: Date,
    rates: Option<&Rates>,
) -> Vec<WidgetView> {
    config
        .widgets
        .iter()
        .filter(|w| config.widget_in_panel(w.kind()))
        .map(|widget| view_of(config, widget, apps, running, today, rates))
        .collect()
}

/// The view of one widget wherever it is (panel or desktop); `None` when it is not configured.
pub fn widget_view(
    config: &Config,
    kind: WidgetKind,
    apps: &[CatalogApp],
    running: &[RunningSetView],
    today: Date,
    rates: Option<&Rates>,
) -> Option<WidgetView> {
    config.widgets.iter().find(|w| w.kind() == kind).map(|w| view_of(config, w, apps, running, today, rates))
}

fn view_of(
    config: &Config,
    widget: &Widget,
    apps: &[CatalogApp],
    running: &[RunningSetView],
    today: Date,
    rates: Option<&Rates>,
) -> WidgetView {
    match widget {
        Widget::Media(_) => WidgetView::Media,
        Widget::RunningSets => WidgetView::RunningSets { sets: running.to_vec() },
        Widget::OpenApps { .. } => WidgetView::OpenApps,
        Widget::Focus(_) => WidgetView::Focus,
        Widget::Subscriptions { entries, options } => {
            WidgetView::Subscriptions { data: Box::new(subs::Data::build(entries, options, apps, today, rates)) }
        }
        Widget::AgentUsage(settings) => WidgetView::AgentUsage { settings: settings.clone() },
        Widget::Github(settings) => WidgetView::Github { settings: settings.clone() },
        Widget::GameReminders(data) => WidgetView::GameReminders { data: data.clone() },
        Widget::Agents(settings) => WidgetView::Agents { settings: settings.clone() },
        Widget::Discord(settings) => WidgetView::Discord { settings: settings.clone() },
        Widget::ZunoActions(settings) => WidgetView::ZunoActions(Box::new(zuno_actions::View {
            settings: settings.clone(),
            state: zuno_actions::State::of(config),
        })),
    }
}

/// "Today", "Tomorrow" or "in N days": the i18n key and count of a renewal `days` away.
pub fn renewal_label(days: i64) -> (&'static str, u64) {
    match days {
        d if d <= 0 => ("widgets.subscriptions.today", 0),
        1 => ("widgets.subscriptions.tomorrow", 1),
        d => ("widgets.subscriptions.inDays", d as u64),
    }
}

/// Running sets only matter while the panel shows their widget.
pub fn shows_running_sets(config: &Config) -> bool {
    config.widget_in_panel(WidgetKind::RunningSets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, count: u32, last: u64, pinned: bool) -> AppView {
        AppView { id: id.into(), name: name.into(), icon: None, pinned, launch_count: count, last_used_at: last }
    }

    fn model(apps: Vec<AppView>, pinned: Vec<PinnedView>) -> HubModel {
        HubModel { pinned, sets: Vec::new(), recent: Vec::new(), apps, hidden: Vec::new(), catalog_ready: true }
    }

    fn names(results: &[SearchResult]) -> Vec<String> {
        results
            .iter()
            .map(|r| match r {
                SearchResult::Set { name, .. } => name.clone(),
                SearchResult::Item(item) => item.name.clone(),
            })
            .collect()
    }

    #[test]
    fn search_ranks_usage_then_recency_then_prefix() {
        let m = model(
            vec![
                app("a", "Code Insiders", 0, 0, false),
                app("b", "VS Code", 3, 10, false),
                app("c", "Codex", 3, 20, false),
                app("d", "Unicode tool", 0, 0, false),
            ],
            Vec::new(),
        );
        assert_eq!(names(&search(&m, "  CODE ")), ["Codex", "VS Code", "Code Insiders", "Unicode tool"]);
        assert!(search(&m, "   ").is_empty());
    }

    #[test]
    fn search_lists_pinned_items_once_and_skips_hidden() {
        // `apps` never holds hidden apps; a pinned hidden app stays out of results too.
        let mut m = model(vec![app("a", "Notes", 0, 0, true)], Vec::new());
        m.pinned.push(PinnedView::Item { item: m.apps[0].as_item() });
        m.pinned.push(PinnedView::Item { item: app("h", "Notepad", 0, 0, true).as_item() });
        m.pinned.push(PinnedView::Set { set_id: "s".into(), name: "Note set".into(), count: 0, preview: Vec::new() });
        m.hidden.push(app("h", "Notepad", 0, 0, false));
        let results = search(&m, "note");
        assert_eq!(names(&results), ["Note set", "Notes"]);
        assert_eq!(results[0].key(), "set:s");
    }

    #[test]
    fn picker_skips_items_already_in_the_set() {
        let apps = vec![app("a", "Alpha", 0, 0, false), app("b", "Beta", 5, 0, false), app("c", "Gamma", 0, 0, false)];
        let in_set = vec![apps[2].as_item()];
        let ids: Vec<&str> = picker_candidates(&apps, &in_set, "").iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(picker_candidates(&apps, &in_set, "alp").len(), 1);
    }

    #[test]
    fn desktop_widgets_leave_the_panel_but_keep_their_view() {
        use crate::widgets::{DesktopWidget, WidgetSize};
        let mut cfg = Config::default();
        cfg.place_on_desktop(DesktopWidget {
            kind: WidgetKind::RunningSets,
            display: String::new(),
            x: 0.0,
            y: 0.0,
            size: WidgetSize::Small,
            locked: false,
        });
        let today = Date::new(2026, 12, 9).unwrap();
        let kinds: Vec<WidgetKind> = widget_views(&cfg, &[], &[], today, None).iter().map(WidgetView::kind).collect();
        assert_eq!(kinds, [WidgetKind::Media, WidgetKind::Subscriptions]);
        assert!(!shows_running_sets(&cfg));
        assert!(widget_view(&cfg, WidgetKind::RunningSets, &[], &[], today, None).is_some());
        // Turning panel back on shows the widget in both panel and desktop.
        assert!(cfg.set_widget_panel(WidgetKind::RunningSets, true));
        assert!(shows_running_sets(&cfg));
        let kinds: Vec<WidgetKind> = widget_views(&cfg, &[], &[], today, None).iter().map(WidgetView::kind).collect();
        assert_eq!(kinds, [WidgetKind::Media, WidgetKind::RunningSets, WidgetKind::Subscriptions]);
    }

    #[test]
    fn a_running_set_lists_every_app_with_its_window() {
        let item = |id: &str| Item {
            id: id.into(),
            name: id.to_uppercase(),
            target: Target::Folder { path: format!(r"C:\{id}") },
        };
        let items = ["a", "b", "c", "d"].map(item).to_vec();
        let set = Set { id: "s".into(), name: "Dev".into(), items, layout: Default::default() };
        let view = RunningSetView::new(&set, &[Some(1), None, Some(3)], 1, &Lookup::new(&[]));
        assert_eq!(view.apps.iter().map(|a| a.window).collect::<Vec<_>>(), [Some(1), None, Some(3), None]);
        assert_eq!(view.open_names(3), "A, C");
        assert_eq!(view.open_names(1), "A, …");
    }

    #[test]
    fn relative_times_match_the_page() {
        assert_eq!(relative_time(5), ("time.now", 0));
        assert_eq!(relative_time(125), ("time.minutes", 2));
        assert_eq!(relative_time(7_300), ("time.hours", 2));
        assert_eq!(relative_time(90_000), ("time.yesterday", 1));
        assert_eq!(relative_time(3 * 86_400 + 5), ("time.days", 3));
        assert_eq!(renewal_label(0).0, "widgets.subscriptions.today");
        assert_eq!(renewal_label(1).0, "widgets.subscriptions.tomorrow");
        assert_eq!(renewal_label(9), ("widgets.subscriptions.inDays", 9));
    }
}
