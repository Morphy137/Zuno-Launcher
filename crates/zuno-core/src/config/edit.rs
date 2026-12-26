//! Pure edits of pinned items and sets. The host calls these under its lock and saves after.

use std::{collections::BTreeMap, path::Path};

use super::{Config, Item, Pinned, Set, Target, WindowLayout};
use crate::{
    catalog::model::{AppKind, CatalogApp},
    focus::FocusSettings,
    widgets::{
        self, AgentUsageSettings, AgentsSettings, DesktopWidget, DiscordSettings, GithubSettings, Subscription, Widget,
        WidgetKind, WidgetSurfaces, subs::Options as SubscriptionOptions,
    },
};

use crate::widgets::zuno_actions::Action;

pub struct DeletedSet {
    pub set: Set,
    index: usize,
    pin: Option<usize>,
    section: Option<usize>,
    active: bool,
    actions: Vec<String>,
}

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

    /// Moves the tile with `key` (see [`Pinned::key`]) to position `to` of the Pinned grid
    /// (clamped). False when nothing moved.
    pub fn move_pinned(&mut self, key: &str, to: usize) -> bool {
        let Some(from) = self.pinned.iter().position(|p| p.key() == key) else { return false };
        let to = to.min(self.pinned.len() - 1);
        if from == to {
            return false;
        }
        let tile = self.pinned.remove(from);
        self.pinned.insert(to, tile);
        true
    }

    /// Whether a widget entry (its saved settings and data) exists in [`Config::widgets`].
    pub fn widget_entry(&self, kind: WidgetKind) -> bool {
        widgets::shows(&self.widgets, kind)
    }

    /// Portable surface flags (`panel`, `dock`) for `kind`. Configured widgets without an explicit
    /// entry default to both enabled; unconfigured widgets have both off.
    pub fn widget_surfaces(&self, kind: WidgetKind) -> WidgetSurfaces {
        if !self.widget_entry(kind) {
            return WidgetSurfaces { panel: false, dock: false, ..Default::default() };
        }
        self.widget_surfaces.get(&kind).copied().unwrap_or_default()
    }

    pub fn widget_in_panel(&self, kind: WidgetKind) -> bool {
        self.widget_entry(kind) && self.widget_surfaces(kind).panel
    }

    pub fn widget_in_dock(&self, kind: WidgetKind) -> bool {
        self.widget_entry(kind) && self.widget_surfaces(kind).dock
    }

    pub fn widget_on_desktop(&self, kind: WidgetKind) -> bool {
        self.widget_entry(kind) && self.desktop_widget(kind).is_some()
    }

    /// Whether any surface (panel, dock or desktop) currently shows `kind`.
    pub fn widget_active(&self, kind: WidgetKind) -> bool {
        self.widget_in_panel(kind) || self.widget_in_dock(kind) || self.widget_on_desktop(kind)
    }

    fn set_surface_flags(&mut self, kind: WidgetKind, surfaces: WidgetSurfaces) {
        if surfaces == WidgetSurfaces::default() {
            self.widget_surfaces.remove(&kind);
        } else {
            self.widget_surfaces.insert(kind, surfaces);
        }
    }

    /// Adds `kind` with default settings and all surfaces off when it has no entry yet.
    pub fn ensure_widget_inactive(&mut self, kind: WidgetKind) -> bool {
        if self.widget_entry(kind) {
            return false;
        }
        self.widgets.push(kind.create());
        self.widget_surfaces.insert(kind, WidgetSurfaces { panel: false, dock: false, ..Default::default() });
        true
    }

    /// Size of the widget's card in the expanded hub panel.
    pub fn set_widget_panel_size(&mut self, kind: WidgetKind, size: crate::widgets::WidgetSize) {
        let mut surfaces = self.widget_surfaces(kind);
        if surfaces.panel && surfaces.size != size {
            surfaces.size = size;
            self.set_surface_flags(kind, surfaces);
        }
    }

    /// Shows or hides `kind` in the hub panel, preserving its saved data, dock and desktop state.
    pub fn set_widget_panel(&mut self, kind: WidgetKind, on: bool) -> bool {
        if on {
            let added = self.ensure_widget_inactive(kind);
            let mut surfaces = self.widget_surfaces(kind);
            if surfaces.panel {
                return added;
            }
            surfaces.panel = true;
            self.set_surface_flags(kind, surfaces);
            true
        } else {
            if !self.widget_entry(kind) {
                return false;
            }
            let mut surfaces = self.widget_surfaces(kind);
            if !surfaces.panel {
                return false;
            }
            surfaces.panel = false;
            self.set_surface_flags(kind, surfaces);
            true
        }
    }

    /// Shows or hides `kind` in the dock, preserving its saved data, panel and desktop state.
    pub fn set_widget_dock(&mut self, kind: WidgetKind, on: bool) -> bool {
        if on {
            let added = self.ensure_widget_inactive(kind);
            let mut surfaces = self.widget_surfaces(kind);
            if surfaces.dock {
                return added;
            }
            surfaces.dock = true;
            self.set_surface_flags(kind, surfaces);
            true
        } else {
            if !self.widget_entry(kind) {
                return false;
            }
            let mut surfaces = self.widget_surfaces(kind);
            if !surfaces.dock {
                return false;
            }
            surfaces.dock = false;
            self.set_surface_flags(kind, surfaces);
            true
        }
    }

    /// Places or updates `placement` on the desktop without changing panel or dock flags.
    /// For a brand-new widget, only the desktop surface is turned on.
    pub fn set_widget_desktop(&mut self, placement: DesktopWidget) -> bool {
        let added = self.ensure_widget_inactive(placement.kind);
        match self.desktop_widgets.iter_mut().find(|w| w.kind == placement.kind) {
            Some(existing) if *existing == placement => added,
            Some(existing) => {
                *existing = placement;
                true
            }
            None => {
                self.desktop_widgets.push(placement);
                true
            }
        }
    }

    /// Moves a widget from the panel onto the desktop: turns panel off, preserves its dock flag,
    /// and upserts the desktop placement.
    pub fn move_widget_to_desktop(&mut self, placement: DesktopWidget) -> bool {
        let kind = placement.kind;
        let placed = self.set_widget_desktop(placement);
        let left_panel = self.set_widget_panel(kind, false);
        placed || left_panel
    }

    /// Removes `kind` from the desktop only, preserving its saved data, panel and dock state.
    pub fn remove_desktop_widget(&mut self, kind: WidgetKind) -> bool {
        let before = self.desktop_widgets.len();
        self.desktop_widgets.retain(|w| w.kind != kind);
        self.desktop_widgets.len() != before
    }

    /// Adds a widget at the end of the panel. False when the panel already has one of that kind.
    pub fn add_widget(&mut self, kind: WidgetKind) -> bool {
        if self.widgets.iter().any(|w| w.kind() == kind) {
            return false;
        }
        self.widgets.push(kind.create());
        true
    }

    /// Removes a widget with its settings and surface flags everywhere.
    pub fn remove_widget(&mut self, kind: WidgetKind) -> bool {
        let before = self.widgets.len();
        let desktop_before = self.desktop_widgets.len();
        let surface_removed = self.widget_surfaces.remove(&kind).is_some();
        self.widgets.retain(|w| w.kind() != kind);
        self.desktop_widgets.retain(|w| w.kind != kind);
        self.widgets.len() != before || self.desktop_widgets.len() != desktop_before || surface_removed
    }

    /// The widget of `kind` is on the desktop.
    pub fn desktop_widget(&self, kind: WidgetKind) -> Option<&DesktopWidget> {
        self.desktop_widgets.iter().find(|w| w.kind == kind)
    }

    /// Puts a widget on the desktop (or moves it there), turning panel off while preserving dock.
    pub fn place_on_desktop(&mut self, placement: DesktopWidget) -> bool {
        self.move_widget_to_desktop(placement)
    }

    /// Changes a desktop widget in place (size, lock). False when it is not on the desktop or
    /// nothing changes.
    pub fn edit_desktop_widget(&mut self, kind: WidgetKind, f: impl FnOnce(&mut DesktopWidget)) -> bool {
        let Some(widget) = self.desktop_widgets.iter_mut().find(|w| w.kind == kind) else { return false };
        let before = widget.clone();
        f(widget);
        *widget != before
    }

    /// Brings a desktop widget back into the panel, where it keeps its place in the order.
    pub fn return_to_panel(&mut self, kind: WidgetKind) -> bool {
        if !self.remove_desktop_widget(kind) {
            return false;
        }
        if self.widget_entry(kind) {
            self.set_widget_panel(kind, true);
        }
        true
    }

    /// Moves a widget to `to` (its index once moved, clamped to the end). False when nothing moves.
    pub fn move_widget(&mut self, kind: WidgetKind, to: usize) -> bool {
        let Some(from) = self.widgets.iter().position(|w| w.kind() == kind) else { return false };
        let to = to.min(self.widgets.len() - 1);
        if to == from {
            return false;
        }
        let widget = self.widgets.remove(from);
        self.widgets.insert(to, widget);
        true
    }

    /// Moves `kind` to visible slot `to` within the currently `visible` dock wells, preserving
    /// the relative slots of hidden or conditionally-inactive dock widgets. False when nothing moves.
    pub fn move_dock_widget(&mut self, kind: WidgetKind, to: usize, visible: &[WidgetKind]) -> bool {
        let clamped_to = to.min(visible.len().saturating_sub(1));
        if visible.iter().position(|k| *k == kind) == Some(clamped_to) {
            return false;
        }
        let before = widgets::resolved_dock_order(&self.dock.widget_order);
        let rest: Vec<WidgetKind> = before.iter().copied().filter(|k| *k != kind).collect();
        let others: Vec<WidgetKind> = visible.iter().copied().filter(|k| *k != kind).collect();
        let target = match others.get(to) {
            Some(next) => rest.iter().position(|k| k == next),
            None => others.last().and_then(|last| rest.iter().position(|k| k == last)).map(|i| i + 1),
        };
        let Some(index) = target else { return false };
        let mut next = rest;
        next.insert(index.min(next.len()), kind);
        if next == before {
            return false;
        }
        if next == widgets::DEFAULT_DOCK_ORDER {
            self.dock.widget_order.clear();
        } else {
            self.dock.widget_order = next;
        }
        true
    }

    /// The Agent usage widget's settings, when it is placed.
    pub fn agent_usage(&self) -> Option<&AgentUsageSettings> {
        self.widgets.iter().find_map(|w| match w {
            Widget::AgentUsage(settings) => Some(settings),
            _ => None,
        })
    }

    /// The Agents widget's settings, when it is placed.
    pub fn agents(&self) -> Option<&AgentsSettings> {
        self.widgets.iter().find_map(|w| match w {
            Widget::Agents(settings) => Some(settings),
            _ => None,
        })
    }

    /// The GitHub widget's settings, when it is placed.
    pub fn github(&self) -> Option<&GithubSettings> {
        self.widgets.iter().find_map(|w| match w {
            Widget::Github(settings) => Some(settings),
            _ => None,
        })
    }

    /// The Discord widget's settings, when it is placed.
    pub fn discord(&self) -> Option<&DiscordSettings> {
        self.widgets.iter().find_map(|w| match w {
            Widget::Discord(settings) => Some(settings),
            _ => None,
        })
    }

    /// Changes the Agents settings. False when it is not placed or nothing changes.
    pub fn edit_agents(&mut self, f: impl FnOnce(&mut AgentsSettings)) -> bool {
        let Some(settings) = self.widgets.iter_mut().find_map(|w| match w {
            Widget::Agents(settings) => Some(settings),
            _ => None,
        }) else {
            return false;
        };
        let before = settings.clone();
        f(settings);
        *settings != before
    }

    /// Changes the GitHub settings. False when it is not placed or nothing changes.
    pub fn edit_github(&mut self, f: impl FnOnce(&mut GithubSettings)) -> bool {
        let Some(settings) = self.widgets.iter_mut().find_map(|w| match w {
            Widget::Github(settings) => Some(settings),
            _ => None,
        }) else {
            return false;
        };
        let before = settings.clone();
        f(settings);
        *settings != before
    }

    /// Changes the Discord settings. False when it is not placed or nothing changes.
    pub fn edit_discord(&mut self, f: impl FnOnce(&mut DiscordSettings)) -> bool {
        let Some(settings) = self.widgets.iter_mut().find_map(|w| match w {
            Widget::Discord(settings) => Some(settings),
            _ => None,
        }) else {
            return false;
        };
        let before = settings.clone();
        f(settings);
        *settings != before
    }

    /// The Focus widget's settings, when it is added.
    pub fn focus_settings(&self) -> Option<&FocusSettings> {
        self.widgets.iter().find_map(|w| match w {
            Widget::Focus(settings) => Some(settings),
            _ => None,
        })
    }

    /// Changes the Agent usage settings. False when it is not placed or nothing changes.
    pub fn edit_agent_usage(&mut self, f: impl FnOnce(&mut AgentUsageSettings)) -> bool {
        let Some(settings) = self.widgets.iter_mut().find_map(|w| match w {
            Widget::AgentUsage(settings) => Some(settings),
            _ => None,
        }) else {
            return false;
        };
        let before = settings.clone();
        f(settings);
        *settings != before
    }

    /// Changes the Focus settings (kept usable). False when the widget is absent or nothing changes.
    pub fn edit_focus(&mut self, f: impl FnOnce(&mut FocusSettings)) -> bool {
        let found = self.widgets.iter_mut().find_map(|w| match w {
            Widget::Focus(settings) => Some(settings),
            _ => None,
        });
        let Some(settings) = found else { return false };
        let mut next = settings.clone();
        f(&mut next);
        let next = next.normalized();
        let changed = *settings != next;
        *settings = next;
        changed
    }

    fn subscriptions_mut(&mut self) -> Option<&mut Vec<Subscription>> {
        self.widgets.iter_mut().find_map(|w| match w {
            Widget::Subscriptions { entries, .. } => Some(entries),
            _ => None,
        })
    }

    /// The Subscriptions widget's entries and options, when it is added.
    pub fn subscriptions(&self) -> Option<(&[Subscription], &SubscriptionOptions)> {
        self.widgets.iter().find_map(|w| match w {
            Widget::Subscriptions { entries, options } => Some((entries.as_slice(), options)),
            _ => None,
        })
    }

    /// Changes the Subscriptions options (normalized); whether anything changed.
    pub fn edit_subscription_options(&mut self, f: impl FnOnce(&mut SubscriptionOptions)) -> bool {
        let found = self.widgets.iter_mut().find_map(|w| match w {
            Widget::Subscriptions { options, .. } => Some(options),
            _ => None,
        });
        let Some(options) = found else { return false };
        let mut next = options.clone();
        f(&mut next);
        let next = next.normalized();
        let changed = *options != next;
        *options = next;
        changed
    }

    /// Adds (empty `id`) or replaces a subscription; blank names are refused. Returns its id, or
    /// `None` when the Subscriptions widget is not in the panel.
    pub fn save_subscription(&mut self, entry: Subscription) -> Option<String> {
        let mut entry = entry.normalized();
        if entry.name.is_empty() {
            return None;
        }
        let entries = self.subscriptions_mut()?;
        if let Some(existing) = entries.iter_mut().find(|e| !entry.id.is_empty() && e.id == entry.id) {
            *existing = entry;
            return Some(existing.id.clone());
        }
        entry.id = new_subscription_id(entries);
        let id = entry.id.clone();
        entries.push(entry);
        Some(id)
    }

    /// A copy of a subscription right after it, with a new id; the new id.
    pub fn duplicate_subscription(&mut self, id: &str) -> Option<String> {
        let entries = self.subscriptions_mut()?;
        let at = entries.iter().position(|e| e.id == id)?;
        let mut copy = entries[at].clone();
        copy.id = new_subscription_id(entries);
        let new = copy.id.clone();
        entries.insert(at + 1, copy);
        Some(new)
    }

    /// Pauses or resumes a subscription; whether it changed.
    pub fn pause_subscription(&mut self, id: &str, paused: bool) -> bool {
        self.subscriptions_mut()
            .and_then(|entries| entries.iter_mut().find(|e| e.id == id))
            .is_some_and(|e| std::mem::replace(&mut e.paused, paused) != paused)
    }

    pub fn remove_subscription(&mut self, id: &str) -> bool {
        self.subscriptions_mut().is_some_and(|entries| {
            let before = entries.len();
            entries.retain(|e| e.id != id);
            entries.len() != before
        })
    }

    pub fn is_hidden(&self, app_id: &str) -> bool {
        self.hidden_apps.iter().any(|id| id == app_id)
    }

    /// Hides a catalog app from All apps and search.
    pub fn hide_app(&mut self, app_id: &str) -> bool {
        if self.is_hidden(app_id) {
            return false;
        }
        self.hidden_apps.push(app_id.to_string());
        true
    }

    pub fn unhide_app(&mut self, app_id: &str) -> bool {
        let before = self.hidden_apps.len();
        self.hidden_apps.retain(|id| id != app_id);
        self.hidden_apps.len() != before
    }

    /// Creates an empty set and pins it as a folder tile; the dock shows it only once it is added
    /// there ([`Self::show_set_in_dock`]). Returns its id.
    pub fn create_set(&mut self, name: &str) -> String {
        if self.dock.sections.is_none() {
            self.dock.sections = Some(self.sets.iter().map(|s| s.id.clone()).collect());
        }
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

    pub fn set_in_dock(&self, set_id: &str) -> bool {
        self.dock.sections.as_ref().is_none_or(|ids| ids.iter().any(|id| id == set_id))
    }

    /// Adds a set to the dock's sections, which follow the order of the sets, or takes it out.
    pub fn show_set_in_dock(&mut self, set_id: &str, on: bool) {
        let ids = self.sets.iter().filter(|s| if s.id == set_id { on } else { self.set_in_dock(&s.id) });
        self.dock.sections = Some(ids.map(|s| s.id.clone()).collect());
    }

    fn run_set_targets(&mut self) -> impl Iterator<Item = (&str, &mut String)> {
        self.widgets
            .iter_mut()
            .filter_map(|w| match w {
                Widget::ZunoActions(settings) => Some(&mut settings.keys),
                _ => None,
            })
            .flatten()
            .filter_map(|key| match &mut key.action {
                Action::RunSet { set } => Some((key.id.as_str(), set)),
                _ => None,
            })
    }

    pub fn take_set(&mut self, set_id: &str) -> Option<DeletedSet> {
        let index = self.sets.iter().position(|s| s.id == set_id)?;
        let pin = self.pinned.iter().position(|p| matches!(p, Pinned::Set { set_id: id } if id == set_id));
        self.pinned.retain(|p| !matches!(p, Pinned::Set { set_id: id } if id == set_id));
        let section = self.dock.sections.as_mut().and_then(|ids| {
            let pos = ids.iter().position(|v| v == set_id);
            ids.retain(|v| v != set_id);
            pos
        });
        let active = self.dock.active_section.as_deref() == Some(set_id);
        if active {
            self.dock.active_section = None;
        }
        let mut actions = Vec::new();
        for (key, target) in self.run_set_targets() {
            if target == set_id {
                actions.push(key.to_owned());
                target.clear();
            }
        }
        Some(DeletedSet { set: self.sets.remove(index), index, pin, section, active, actions })
    }

    pub fn restore_set(&mut self, deleted: DeletedSet) {
        let DeletedSet { set, index, pin, section, active, actions } = deleted;
        let id = set.id.clone();
        if self.set(&id).is_some() {
            return;
        }
        self.sets.insert(index.min(self.sets.len()), set);
        if let Some(pos) = pin {
            self.pinned.insert(pos.min(self.pinned.len()), Pinned::Set { set_id: id.clone() });
        }
        if let (Some(ids), Some(pos)) = (&mut self.dock.sections, section) {
            ids.insert(pos.min(ids.len()), id.clone());
        }
        if active {
            self.dock.active_section = Some(id.clone());
        }
        for (key, target) in self.run_set_targets() {
            if target.is_empty() && actions.iter().any(|v| v == key) {
                target.clone_from(&id);
            }
        }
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

fn new_subscription_id(entries: &[Subscription]) -> String {
    (1..)
        .map(|n| format!("sub-{n}"))
        .find(|candidate| entries.iter().all(|e| &e.id != candidate))
        .expect("unbounded range")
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
    fn set_sections_round_trip_beyond_visible_dots() {
        let mut cfg = Config::default();
        cfg.create_set("Hidden");
        let ids: Vec<_> = (0..32).map(|n| cfg.create_set(&n.to_string())).collect();
        ids.iter().for_each(|id| cfg.show_set_in_dock(id, true));
        cfg.dock.active_section = ids.last().cloned();
        let loaded = crate::config::parse(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(loaded.dock.active_section, cfg.dock.active_section);
        assert_eq!(loaded.dock.sections, Some(ids));
        assert_eq!(loaded.sets, cfg.sets);
    }

    #[test]
    fn a_new_set_leaves_the_dock_as_it_was() {
        // "Every set" from an older config: the ones it has stay, the new one waits to be added.
        let mut cfg =
            Config { sets: ["a", "b"].map(|id| Set { id: id.into(), ..Set::default() }).into(), ..Config::default() };
        assert!(cfg.dock.sections.is_none() && cfg.set_in_dock("a"));
        let id = cfg.create_set("Work");
        assert!(cfg.set_in_dock("a") && cfg.set_in_dock("b") && !cfg.set_in_dock(&id));
        cfg.show_set_in_dock("a", false);
        cfg.show_set_in_dock(&id, true);
        assert_eq!(cfg.dock.sections, Some(vec!["b".into(), id]));
        cfg.show_set_in_dock("a", true);
        assert_eq!(cfg.dock.sections.as_ref().unwrap()[0], "a");
    }

    #[test]
    fn set_dock_opt_out_and_undo() {
        let mut cfg = Config::default();
        let hidden = cfg.create_set("Hidden");
        assert_eq!(cfg.dock.sections, Some(vec![]));
        let id = cfg.create_set("Work");
        cfg.show_set_in_dock(&id, true);
        assert_eq!(cfg.dock.sections, Some(vec![id.clone()]));
        cfg.dock.active_section = Some(id.clone());
        cfg.add_to_set(&id, Item::folder("C:/Test"));
        let mut keys = crate::widgets::zuno_actions::Settings::default();
        keys.add(Action::RunSet { set: id.clone() });
        cfg.widgets.push(Widget::ZunoActions(keys));
        let before = cfg.clone();
        let deleted = cfg.take_set(&id).unwrap();
        assert_eq!(cfg.dock.sections, Some(vec![]));
        assert!(cfg.dock.active_section.is_none());
        assert!(cfg.run_set_targets().all(|(_, target)| target != &id));
        cfg.restore_set(deleted);
        assert_eq!(cfg, before);
        let deleted = cfg.take_set(&hidden).unwrap();
        cfg.restore_set(deleted);
        assert_eq!(cfg, before);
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

        assert!(cfg.take_set(&dev).is_some());
        assert!(cfg.take_set(&dev).is_none());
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

    #[test]
    fn pinned_tiles_move_by_key() {
        let mut cfg = Config::default();
        cfg.pin(Item::folder(r"C:\a"));
        let set = cfg.create_set("Dev");
        cfg.pin(Item::folder(r"C:\b"));
        let keys = |c: &Config| c.pinned.iter().map(Pinned::key).collect::<Vec<_>>();
        assert_eq!(keys(&cfg), [r"folder:c:\a", "set:set-1", r"folder:c:\b"]);
        assert!(cfg.move_pinned(r"folder:c:\b", 0));
        assert!(cfg.move_pinned(&format!("set:{set}"), 0));
        assert!(cfg.move_pinned(&format!("set:{set}"), 99));
        assert_eq!(keys(&cfg), [r"folder:c:\b", r"folder:c:\a", "set:set-1"]);
        assert!(!cfg.move_pinned("set:set-1", 2));
        assert!(!cfg.move_pinned("missing", 0));
    }

    #[test]
    fn widgets_are_unique_and_reorderable() {
        let mut cfg = Config::default();
        let kinds = |c: &Config| c.widgets.iter().map(Widget::kind).collect::<Vec<_>>();
        assert_eq!(kinds(&cfg), WidgetKind::DEFAULT);
        assert!(!cfg.add_widget(WidgetKind::Media));
        assert!(cfg.move_widget(WidgetKind::Subscriptions, 1));
        assert!(!cfg.move_widget(WidgetKind::Media, 0));
        assert_eq!(kinds(&cfg), [WidgetKind::Media, WidgetKind::Subscriptions, WidgetKind::RunningSets]);
        assert!(cfg.move_widget(WidgetKind::Media, 9), "past the end lands last");
        assert_eq!(kinds(&cfg), [WidgetKind::Subscriptions, WidgetKind::RunningSets, WidgetKind::Media]);
        assert!(cfg.move_widget(WidgetKind::Media, 0));
        assert!(cfg.remove_widget(WidgetKind::Media));
        assert!(!cfg.remove_widget(WidgetKind::Media));
        assert!(cfg.add_widget(WidgetKind::Media));
        assert_eq!(kinds(&cfg).last(), Some(&WidgetKind::Media));
    }

    #[test]
    fn widgets_move_between_panel_and_desktop() {
        use crate::widgets::WidgetSize;
        let mut cfg = Config::default();
        let place = |x: f32| DesktopWidget {
            kind: WidgetKind::Media,
            display: "d".into(),
            x,
            y: 5.0,
            size: WidgetSize::Medium,
            locked: false,
        };
        assert!(cfg.place_on_desktop(place(10.0)));
        assert!(!cfg.place_on_desktop(place(10.0)));
        assert!(cfg.place_on_desktop(place(20.0)));
        assert_eq!(cfg.desktop_widgets.len(), 1);
        assert_eq!(cfg.widgets.len(), 3, "settings stay in the panel list");
        assert!(cfg.edit_desktop_widget(WidgetKind::Media, |w| w.locked = true));
        assert!(!cfg.edit_desktop_widget(WidgetKind::Media, |w| w.locked = true));
        assert!(cfg.desktop_widget(WidgetKind::Media).is_some_and(|w| w.locked && w.x == 20.0));
        assert!(cfg.return_to_panel(WidgetKind::Media));
        assert!(!cfg.return_to_panel(WidgetKind::Media));
        // Removing a desktop widget removes it everywhere; placing a removed kind adds it back.
        cfg.place_on_desktop(place(0.0));
        assert!(cfg.remove_widget(WidgetKind::Media));
        assert!(cfg.desktop_widgets.is_empty() && cfg.widgets.len() == 2);
        assert!(cfg.place_on_desktop(place(0.0)));
        assert_eq!(cfg.widgets.len(), 3);
        // Removing an orphaned desktop entry (absent from `widgets`) still reports a change.
        cfg.widgets.retain(|w| w.kind() != WidgetKind::Media);
        assert!(cfg.desktop_widget(WidgetKind::Media).is_some());
        assert!(cfg.remove_widget(WidgetKind::Media));
        assert!(cfg.desktop_widget(WidgetKind::Media).is_none());
        assert!(!cfg.remove_widget(WidgetKind::Media));
    }

    #[test]
    fn subscriptions_are_saved_inside_their_widget() {
        use crate::widgets::Date;
        let mut cfg = Config::default();
        let entry = |id: &str, name: &str| Subscription {
            id: id.into(),
            name: name.into(),
            ..Subscription::blank(Date::new(2026, 12, 20).unwrap())
        };
        assert_eq!(cfg.save_subscription(entry("", " Spotify ")).as_deref(), Some("sub-1"));
        assert_eq!(cfg.save_subscription(entry("", "ChatGPT")).as_deref(), Some("sub-2"));
        assert_eq!(cfg.save_subscription(entry("", "  ")), None);
        assert_eq!(cfg.save_subscription(entry("sub-1", "Spotify Duo")).as_deref(), Some("sub-1"));
        let names = |c: &Config| c.subscriptions().unwrap().0.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&cfg), ["Spotify Duo", "ChatGPT"]);
        assert_eq!(cfg.duplicate_subscription("sub-1").as_deref(), Some("sub-3"));
        assert_eq!(names(&cfg), ["Spotify Duo", "Spotify Duo", "ChatGPT"]);
        assert!(cfg.pause_subscription("sub-2", true));
        assert!(!cfg.pause_subscription("sub-2", true));
        assert!(cfg.subscriptions().unwrap().0.iter().any(|e| e.id == "sub-2" && e.paused));
        assert!(cfg.edit_subscription_options(|o| o.currency = "eur".into()));
        assert_eq!(cfg.subscriptions().unwrap().1.currency, "EUR");
        assert!(cfg.remove_subscription("sub-3"));
        assert!(cfg.remove_subscription("sub-1"));
        assert!(!cfg.remove_subscription("sub-1"));
        cfg.remove_widget(WidgetKind::Subscriptions);
        assert_eq!(cfg.save_subscription(entry("", "Netflix")), None);
    }

    #[test]
    fn apps_hide_and_unhide_once() {
        let mut cfg = Config::default();
        assert!(cfg.hide_app("win32:x"));
        assert!(!cfg.hide_app("win32:x"));
        assert!(cfg.is_hidden("win32:x"));
        assert!(cfg.unhide_app("win32:x"));
        assert!(!cfg.unhide_app("win32:x"));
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

    #[test]
    fn panel_sizes_round_trip_independently() {
        use crate::widgets::WidgetSize;
        let mut cfg = Config::default();
        let kind = WidgetKind::OpenApps;
        cfg.set_widget_panel(kind, true);
        let before = cfg.clone();
        cfg.set_widget_panel_size(kind, WidgetSize::Large);
        let mut restored = crate::config::parse(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(restored.widget_surfaces(kind).size, WidgetSize::Large);
        assert_eq!(restored.widget_surfaces(WidgetKind::Media).size, WidgetSize::Medium);
        assert!(restored.widget_in_panel(kind) && !restored.widget_in_dock(kind));
        restored.set_widget_panel_size(kind, WidgetSize::Medium);
        assert_eq!(restored, before);
    }

    #[test]
    fn a_compact_panel_card_becomes_a_small_one() {
        use crate::widgets::WidgetSize;
        let mut json = serde_json::to_value(Config::default()).unwrap();
        json["widgetSurfaces"] = serde_json::json!({ "media": { "panel": true, "dock": true, "compact": true } });
        let cfg = crate::config::parse(&json.to_string()).unwrap();
        assert_eq!(cfg.widget_surfaces(WidgetKind::Media).size, WidgetSize::Small);
        assert!(!serde_json::to_string(&cfg).unwrap().contains("compact\":true"));
    }

    #[test]
    fn independent_widget_surfaces_and_inactive_retention() {
        use crate::widgets::{Date, WidgetSize};
        let mut cfg = Config::default();
        let desktop_at = |kind: WidgetKind, x: f32| DesktopWidget {
            kind,
            display: "d".into(),
            x,
            y: 10.0,
            size: WidgetSize::Medium,
            locked: false,
        };

        // Default widgets start with panel + dock enabled and desktop off.
        assert!(cfg.widget_entry(WidgetKind::Subscriptions));
        assert!(cfg.widget_in_panel(WidgetKind::Subscriptions));
        assert!(cfg.widget_in_dock(WidgetKind::Subscriptions));
        assert!(!cfg.widget_on_desktop(WidgetKind::Subscriptions));
        assert!(cfg.widget_active(WidgetKind::Subscriptions));

        // Brand-new widget: enabling one surface never enables the others.
        assert!(!cfg.widget_entry(WidgetKind::Focus));
        assert!(!cfg.widget_active(WidgetKind::Focus));
        assert!(cfg.set_widget_panel(WidgetKind::Focus, true));
        assert!(cfg.widget_in_panel(WidgetKind::Focus));
        assert!(!cfg.widget_in_dock(WidgetKind::Focus));
        assert!(!cfg.widget_on_desktop(WidgetKind::Focus));
        assert!(!cfg.set_widget_panel(WidgetKind::Focus, true));

        assert!(cfg.set_widget_dock(WidgetKind::Github, true));
        assert!(!cfg.widget_in_panel(WidgetKind::Github));
        assert!(cfg.widget_in_dock(WidgetKind::Github));
        assert!(!cfg.widget_on_desktop(WidgetKind::Github));

        assert!(cfg.set_widget_desktop(desktop_at(WidgetKind::Discord, 50.0)));
        assert!(!cfg.widget_in_panel(WidgetKind::Discord));
        assert!(!cfg.widget_in_dock(WidgetKind::Discord));
        assert!(cfg.widget_on_desktop(WidgetKind::Discord));

        // Option A: turning all surfaces off retains saved data while widget_active becomes false.
        let sub = Subscription {
            id: String::new(),
            name: "Spotify".into(),
            ..Subscription::blank(Date::new(2026, 12, 20).unwrap())
        };
        assert!(cfg.save_subscription(sub).is_some());
        assert!(cfg.set_widget_panel(WidgetKind::Subscriptions, false));
        assert!(cfg.set_widget_dock(WidgetKind::Subscriptions, false));
        assert!(cfg.widget_entry(WidgetKind::Subscriptions));
        assert!(!cfg.widget_active(WidgetKind::Subscriptions));
        assert_eq!(cfg.subscriptions().unwrap().0.len(), 1);

        // Panel + desktop simultaneously, then remove_desktop_widget keeps panel & dock.
        assert!(cfg.set_widget_panel(WidgetKind::Subscriptions, true));
        assert!(cfg.set_widget_desktop(desktop_at(WidgetKind::Subscriptions, 20.0)));
        assert!(cfg.widget_in_panel(WidgetKind::Subscriptions) && cfg.widget_on_desktop(WidgetKind::Subscriptions));
        assert!(cfg.remove_desktop_widget(WidgetKind::Subscriptions));
        assert!(cfg.widget_in_panel(WidgetKind::Subscriptions) && !cfg.widget_on_desktop(WidgetKind::Subscriptions));

        // move_widget_to_desktop turns panel off while preserving dock.
        assert!(cfg.widget_in_dock(WidgetKind::Media));
        assert!(cfg.move_widget_to_desktop(desktop_at(WidgetKind::Media, 100.0)));
        assert!(!cfg.widget_in_panel(WidgetKind::Media));
        assert!(cfg.widget_in_dock(WidgetKind::Media));
        assert!(cfg.widget_on_desktop(WidgetKind::Media));

        // Explicit remove_widget deletes entry, desktop placement, and surface flags.
        assert!(cfg.remove_widget(WidgetKind::Media));
        assert!(!cfg.widget_entry(WidgetKind::Media));
        assert!(!cfg.widget_active(WidgetKind::Media));
        assert!(!cfg.widget_surfaces.contains_key(&WidgetKind::Media));
        assert!(cfg.desktop_widget(WidgetKind::Media).is_none());
    }

    #[test]
    fn dock_widget_order_reorders_preserving_hidden_slots_and_round_trips() {
        use WidgetKind::{Focus, Media, RunningSets, Subscriptions, ZunoActions};

        let mut cfg = Config::default();
        let visible = [Subscriptions, Focus, Media];

        // No-op move returns false and keeps default empty list.
        assert!(!cfg.move_dock_widget(Subscriptions, 0, &visible));
        assert!(cfg.dock.widget_order.is_empty());

        // Move Media before Subscriptions (visible index 0).
        assert!(cfg.move_dock_widget(Media, 0, &visible));
        let full = widgets::resolved_dock_order(&cfg.dock.widget_order);
        let pos = |k: WidgetKind| full.iter().position(|x| *x == k).unwrap();
        assert!(pos(Media) < pos(Subscriptions));
        assert!(pos(Subscriptions) < pos(RunningSets), "hidden well stays in relative order");
        assert!(pos(RunningSets) < pos(Focus));

        // Move Subscriptions to visible end (index 2 -> after Focus, before hidden ZunoActions).
        let visible2 = [Media, Subscriptions, Focus];
        assert!(cfg.move_dock_widget(Subscriptions, 2, &visible2));
        let full2 = widgets::resolved_dock_order(&cfg.dock.widget_order);
        let pos2 = |k: WidgetKind| full2.iter().position(|x| *x == k).unwrap();
        assert!(pos2(Media) < pos2(Focus));
        assert!(pos2(Focus) < pos2(Subscriptions));
        assert!(pos2(Subscriptions) < pos2(ZunoActions));

        // Toggling dock off and back on preserves saved dock order.
        let saved_order = cfg.dock.widget_order.clone();
        assert!(cfg.set_widget_dock(Media, false));
        assert_eq!(cfg.dock.widget_order, saved_order);
        assert!(cfg.set_widget_dock(Media, true));
        assert_eq!(cfg.dock.widget_order, saved_order);

        // Serde round-trip and portable export preserve dock.widgetOrder.
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"widgetOrder\""));
        let decoded: Config = crate::config::parse(&json).unwrap();
        assert_eq!(decoded.dock.widget_order, cfg.dock.widget_order);

        let portable = cfg.to_portable(&crate::config::PathEnv::default());
        assert_eq!(portable.dock.widget_order, cfg.dock.widget_order);

        // Unknown widget kinds inside dock.widgetOrder do not break DockConfig under lenient::tolerant.
        let with_unknown = r#"{
            "version": 10,
            "dock": {
                "autoHide": false,
                "widgetOrder": ["media", "futureWidget", "media", "focus"]
            }
        }"#;
        let parsed = crate::config::parse(with_unknown).unwrap();
        assert!(!parsed.dock.auto_hide, "DockConfig fields stay intact");
        assert_eq!(parsed.dock.widget_order, [Media, Focus]);

        // Reordering all 12 wells works cleanly and returning to default clears widget_order.
        let mut all_cfg = Config::default();
        let all = widgets::DEFAULT_DOCK_ORDER;
        assert!(all_cfg.move_dock_widget(Subscriptions, 1, &all));
        assert!(!all_cfg.dock.widget_order.is_empty());
        let moved_all = all_cfg.dock.widget_order.clone();
        assert!(all_cfg.move_dock_widget(Subscriptions, 0, &moved_all));
        assert!(all_cfg.dock.widget_order.is_empty());
    }
}
