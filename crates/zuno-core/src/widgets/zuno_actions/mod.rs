//! Zuno actions: a grid of keys, mostly for the dock. The keys and their options are the widget's
//! settings in the config; what they show (on or off, the dock's shape, the active set) is read
//! from the config, so the widget needs no source of its own.

pub mod icons;

use serde::{Deserialize, Deserializer, Serialize};

use super::Widget;
use crate::{
    config::{Config, DockShape},
    theme::DEFAULT_THEME_ID,
};

/// The dark theme the Theme key switches to when it remembers no other one.
const DARK_THEME_ID: &str = "graphite";

/// Keys the dock well can be limited to.
pub const WELL_CHOICES: [u8; 4] = [2, 3, 4, 6];

/// A screen edge an Edge key can put the dock on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Bottom,
    #[default]
    Top,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Self; 4] = [Self::Bottom, Self::Top, Self::Left, Self::Right];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeMode {
    #[default]
    Cycle,
    Fixed,
}

/// The groups of the action library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Dock,
    Zuno,
    Run,
}

impl Group {
    pub const ALL: [Self; 3] = [Self::Dock, Self::Zuno, Self::Run];
}

/// What a key does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum Action {
    AutoHide,
    NextSet,
    PreviousSet,
    MoveEdge,
    Shape,
    Fullscreen,
    Lock,
    NewDock,
    HideDock,
    Theme,
    OpenZuno,
    Search,
    Settings,
    RunSet {
        #[serde(default)]
        set: String,
    },
    OpenFolder {
        #[serde(default)]
        path: String,
    },
    OpenUrl {
        #[serde(default)]
        url: String,
    },
    RunScript {
        #[serde(default)]
        path: String,
    },
}

impl Action {
    /// Every action a key can be given, in library order and with empty parameters.
    pub fn library() -> Vec<Self> {
        vec![
            Self::AutoHide,
            Self::NextSet,
            Self::PreviousSet,
            Self::Shape,
            Self::Fullscreen,
            Self::HideDock,
            Self::Theme,
            Self::OpenZuno,
            Self::Search,
            Self::Settings,
            Self::RunSet { set: String::new() },
            Self::OpenFolder { path: String::new() },
            Self::OpenUrl { url: String::new() },
            Self::RunScript { path: String::new() },
        ]
    }

    /// Stable name (the serialized tag), used for ids and dictionary keys.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::AutoHide => "autoHide",
            Self::NextSet => "nextSet",
            Self::PreviousSet => "previousSet",
            Self::MoveEdge => "moveEdge",
            Self::Shape => "shape",
            Self::Fullscreen => "fullscreen",
            Self::Lock => "lock",
            Self::NewDock => "newDock",
            Self::HideDock => "hideDock",
            Self::Theme => "theme",
            Self::OpenZuno => "openZuno",
            Self::Search => "search",
            Self::Settings => "settings",
            Self::RunSet { .. } => "runSet",
            Self::OpenFolder { .. } => "openFolder",
            Self::OpenUrl { .. } => "openUrl",
            Self::RunScript { .. } => "runScript",
        }
    }

    /// Default glyph ([`icons`]).
    pub fn icon(&self) -> &'static str {
        match self {
            Self::AutoHide => "eyeClosed",
            Self::NextSet => "transfer",
            Self::PreviousSet => "undo",
            Self::MoveEdge => "alignBottom",
            Self::Shape => "shapes",
            Self::Fullscreen => "fullScreen",
            Self::Lock => "lock",
            Self::NewDock => "addCircle",
            Self::HideDock => "minimize",
            Self::Theme => "moon",
            Self::OpenZuno => "home",
            Self::Search => "search",
            Self::Settings => "settings",
            Self::RunSet { .. } => "layers",
            Self::OpenFolder { .. } => "folder",
            Self::OpenUrl { .. } => "link",
            Self::RunScript { .. } => "code",
        }
    }

    pub fn group(&self) -> Group {
        match self {
            Self::Theme | Self::OpenZuno | Self::Search | Self::Settings => Group::Zuno,
            Self::RunSet { .. } | Self::OpenFolder { .. } | Self::OpenUrl { .. } | Self::RunScript { .. } => Group::Run,
            _ => Group::Dock,
        }
    }

    /// The dock has one place and one instance for now: moving it, locking it or adding another
    /// one has nothing to call yet. Such a key stays in the config, but no surface shows it.
    pub fn available(&self) -> bool {
        !matches!(self, Self::MoveEdge | Self::Lock | Self::NewDock)
    }

    /// Run actions point at something, so the grid may hold several of each.
    pub fn repeatable(&self) -> bool {
        self.group() == Group::Run
    }
}

fn yes() -> bool {
    true
}

fn default_edges() -> Vec<Edge> {
    vec![Edge::Bottom, Edge::Top]
}

/// One key of the grid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub id: String,
    #[serde(flatten)]
    pub action: Action,
    /// A glyph other than the action's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// A label other than the automatic one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Global shortcut (`zuno_shell::Accelerator` syntax).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
    /// Offered to the dock well.
    #[serde(default)]
    pub well: bool,
    /// Edge and Shape keys: the current value is the label.
    #[serde(default = "yes")]
    pub state_label: bool,
    #[serde(default)]
    pub edge_mode: EdgeMode,
    /// Edges a cycling Edge key goes through.
    #[serde(default = "default_edges")]
    pub edges: Vec<Edge>,
    /// Edge of a fixed Edge key.
    #[serde(default)]
    pub fixed_edge: Edge,
}

impl Key {
    pub fn new(id: impl Into<String>, action: Action) -> Self {
        Self {
            id: id.into(),
            action,
            icon: None,
            label: None,
            hotkey: None,
            well: false,
            state_label: true,
            edge_mode: EdgeMode::default(),
            edges: default_edges(),
            fixed_edge: Edge::default(),
        }
    }

    /// The glyph to draw: the chosen one when this build has it, else the action's.
    pub fn glyph(&self) -> &str {
        self.icon
            .as_deref()
            .filter(|name| icons::GLYPHS.iter().any(|(n, _)| n == name))
            .unwrap_or_else(|| self.action.icon())
    }

    /// Whether the key switches something on and off.
    pub fn is_toggle(&self) -> bool {
        matches!(self.action, Action::AutoHide | Action::Fullscreen | Action::Theme)
    }

    /// Whether the key shows as on. `dark` is the window theme's scheme.
    pub fn is_on(&self, state: &State, dark: bool) -> bool {
        match self.action {
            Action::AutoHide => state.auto_hide,
            Action::Fullscreen => state.over_fullscreen,
            Action::Theme => dark,
            _ => false,
        }
    }
}

/// The widget's settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    #[serde(deserialize_with = "lenient_keys")]
    pub keys: Vec<Key>,
    /// How many keys the dock well holds.
    pub well_keys: u8,
    /// Names under the keys.
    pub labels: bool,
    /// The shape and set line next to the title.
    pub status: bool,
    /// Keys that are on take the accent.
    pub highlight: bool,
    pub confirm_new_dock: bool,
    /// The theme the Theme key came from, so pressing it twice goes back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_theme: Option<String>,
}

/// Skips keys this build does not understand instead of dropping the whole widget.
fn lenient_keys<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Key>, D::Error> {
    let raw = Vec::<serde_json::Value>::deserialize(deserializer)?;
    let mut keys: Vec<Key> = Vec::new();
    for value in raw {
        if let Ok(key) = serde_json::from_value::<Key>(value)
            && keys.iter().all(|k| k.id != key.id)
        {
            keys.push(key);
        }
    }
    Ok(keys)
}

impl Default for Settings {
    fn default() -> Self {
        let key = |action: Action, well: bool| Key { well, ..Key::new(action.slug(), action) };
        Self {
            keys: vec![
                key(Action::AutoHide, true),
                key(Action::NextSet, true),
                key(Action::Theme, true),
                key(Action::Search, true),
                key(Action::Shape, false),
                key(Action::Fullscreen, false),
                key(Action::HideDock, false),
                key(Action::Settings, false),
            ],
            well_keys: 4,
            labels: true,
            status: true,
            highlight: true,
            confirm_new_dock: false,
            other_theme: None,
        }
    }
}

impl Settings {
    pub fn key(&self, id: &str) -> Option<&Key> {
        self.keys.iter().find(|k| k.id == id)
    }

    /// The keys every surface shows, in grid order.
    pub fn visible(&self) -> impl Iterator<Item = &Key> {
        self.keys.iter().filter(|k| k.action.available())
    }

    /// The keys of the dock well, in grid order.
    pub fn well(&self) -> impl Iterator<Item = &Key> {
        self.visible().filter(|k| k.well).take(usize::from(self.well_keys))
    }

    pub fn has(&self, action: &Action) -> bool {
        self.keys.iter().any(|k| k.action.slug() == action.slug())
    }

    /// Appends a key for `action` and returns its id. A single-use action already in the grid
    /// returns that key.
    pub fn add(&mut self, action: Action) -> String {
        if !action.repeatable()
            && let Some(key) = self.keys.iter().find(|k| k.action.slug() == action.slug())
        {
            return key.id.clone();
        }
        let slug = action.slug();
        let mut id = slug.to_string();
        let mut n = 2;
        while self.key(&id).is_some() {
            id = format!("{slug}-{n}");
            n += 1;
        }
        self.keys.push(Key::new(id.clone(), action));
        id
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| k.id != id);
        self.keys.len() != before
    }

    /// Moves a key to position `to` of the visible grid.
    pub fn move_to(&mut self, id: &str, to: usize) -> bool {
        let Some(from) = self.keys.iter().position(|k| k.id == id) else { return false };
        let places: Vec<usize> = (0..self.keys.len()).filter(|&i| self.keys[i].action.available()).collect();
        let Some(&to) = places.get(to).or(places.last()) else { return false };
        if from == to {
            return false;
        }
        let key = self.keys.remove(from);
        self.keys.insert(to, key);
        true
    }

    /// Stores an edited key in its place.
    pub fn put(&mut self, key: Key) -> bool {
        match self.keys.iter_mut().find(|k| k.id == key.id) {
            Some(slot) if *slot != key => {
                *slot = key;
                true
            }
            _ => false,
        }
    }
}

/// What the keys reflect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub auto_hide: bool,
    /// The dock stays over fullscreen apps.
    pub over_fullscreen: bool,
    pub shape: DockShape,
    /// Name of the set the dock shows.
    pub set: Option<String>,
}

impl State {
    pub fn of(config: &Config) -> Self {
        Self {
            auto_hide: config.dock.auto_hide,
            over_fullscreen: !config.dock.hide_on_fullscreen,
            shape: config.appearance.dock_shape,
            set: crate::dock::view::active_set(config).map(|s| s.name.clone()),
        }
    }
}

/// What the widget draws anywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub settings: Settings,
    pub state: State,
}

/// What a surface asks the app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// A key was pressed (its id).
    Run(String),
    /// Open the settings page, with this key selected.
    Edit(Option<String>),
    /// The dock's set changed: the other surfaces read the config again.
    Refresh,
    /// Settings recorded a shortcut: is Windows willing to give it?
    Probe(String),
}

impl Config {
    /// Settings of the Zuno actions widget, when it is added.
    pub fn zuno_actions(&self) -> Option<&Settings> {
        self.widgets.iter().find_map(|w| match w {
            Widget::ZunoActions(settings) => Some(settings),
            _ => None,
        })
    }

    /// Edits the widget's settings; false when it is not added or nothing changed.
    pub fn edit_zuno_actions(&mut self, f: impl FnOnce(&mut Settings)) -> bool {
        let Some(settings) = self.widgets.iter_mut().find_map(|w| match w {
            Widget::ZunoActions(settings) => Some(settings),
            _ => None,
        }) else {
            return false;
        };
        let before = settings.clone();
        f(settings);
        *settings != before
    }

    /// Runs a key whose whole effect is a setting; false for the other actions.
    pub fn press_dock_key(&mut self, action: &Action) -> bool {
        match action {
            Action::AutoHide => self.dock.auto_hide = !self.dock.auto_hide,
            Action::Fullscreen => self.dock.hide_on_fullscreen = !self.dock.hide_on_fullscreen,
            Action::Shape => {
                self.appearance.dock_shape = match self.appearance.dock_shape {
                    DockShape::TightNotch => DockShape::FloatingIsland,
                    DockShape::FloatingIsland => DockShape::FlushTab,
                    DockShape::FlushTab => DockShape::TightNotch,
                }
            }
            _ => return false,
        }
        true
    }

    /// Switches between light and dark: back to the theme the key came from when it has the other
    /// scheme (`is_dark` tells), else to the default light or dark theme.
    pub fn press_theme_key(&mut self, dark: bool, is_dark: impl Fn(&str) -> bool) {
        let current = self.appearance.theme.clone();
        let remembered = self.zuno_actions().and_then(|s| s.other_theme.clone());
        let next = remembered.filter(|id| *id != current && is_dark(id) != dark).unwrap_or_else(|| {
            let fallback = if dark { DEFAULT_THEME_ID } else { DARK_THEME_ID };
            fallback.to_string()
        });
        self.appearance.theme = next;
        self.edit_zuno_actions(|s| s.other_theme = Some(current));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::WidgetKind;

    fn config() -> Config {
        let mut config = Config::default();
        assert!(config.add_widget(WidgetKind::ZunoActions));
        config
    }

    #[test]
    fn the_default_panel_does_not_hold_the_widget() {
        assert!(Config::default().zuno_actions().is_none());
    }

    #[test]
    fn the_default_well_holds_the_designed_keys() {
        let well: Vec<_> = Settings::default().well().map(|k| k.action.slug()).collect();
        assert_eq!(well, ["autoHide", "nextSet", "theme", "search"]);
    }

    #[test]
    fn keys_the_dock_cannot_run_yet_stay_in_the_config_only() {
        let mut settings = Settings::default();
        let key = |action: Action| Key { well: true, ..Key::new(action.slug(), action) };
        settings.keys =
            [Action::MoveEdge, Action::AutoHide, Action::Lock, Action::NewDock, Action::Theme].map(key).to_vec();
        let slugs = |keys: Vec<&Key>| keys.iter().map(|k| k.action.slug()).collect::<Vec<_>>();
        assert_eq!(slugs(settings.visible().collect()), ["autoHide", "theme"]);
        assert_eq!(slugs(settings.well().collect()), ["autoHide", "theme"]);
        // Positions are the ones on screen.
        assert!(settings.move_to("theme", 0));
        assert_eq!(slugs(settings.visible().collect()), ["theme", "autoHide"]);
        assert!(!settings.move_to("autoHide", 1));
        let again: Settings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(again.keys.len(), 5);
        assert!(Action::library().iter().all(Action::available));
    }

    #[test]
    fn settings_round_trip_and_skip_unknown_keys() {
        let widget: Widget = serde_json::from_str(
            r#"{ "kind": "zunoActions", "keys": [
                { "id": "a", "action": "runSet", "set": "dev", "well": true },
                { "id": "b", "action": "teleport" },
                { "id": "a", "action": "lock" }
            ] }"#,
        )
        .unwrap();
        let Widget::ZunoActions(settings) = &widget else { panic!("zuno actions") };
        assert_eq!(settings.keys.len(), 1);
        assert_eq!(settings.keys[0].action, Action::RunSet { set: "dev".into() });
        assert_eq!(settings.well_keys, 4);
        let again: Widget = serde_json::from_str(&serde_json::to_string(&widget).unwrap()).unwrap();
        assert_eq!(again, widget);
    }

    #[test]
    fn adding_removing_and_moving_keys() {
        let mut settings = Settings::default();
        assert_eq!(settings.add(Action::AutoHide), "autoHide");
        assert_eq!(settings.keys.len(), 8);
        let first = settings.add(Action::RunSet { set: "a".into() });
        let second = settings.add(Action::RunSet { set: "b".into() });
        assert_eq!((first.as_str(), second.as_str()), ("runSet", "runSet-2"));
        assert!(settings.move_to("runSet-2", 0));
        assert_eq!(settings.keys[0].id, "runSet-2");
        assert!(!settings.move_to("runSet-2", 0));
        assert!(settings.remove("runSet-2") && !settings.remove("runSet-2"));
    }

    #[test]
    fn dock_keys_toggle_the_dock_settings() {
        let mut config = config();
        assert!(config.press_dock_key(&Action::AutoHide));
        assert!(!State::of(&config).auto_hide);
        assert!(config.press_dock_key(&Action::Fullscreen));
        assert!(State::of(&config).over_fullscreen);
        for shape in [DockShape::FloatingIsland, DockShape::FlushTab, DockShape::TightNotch] {
            assert!(config.press_dock_key(&Action::Shape));
            assert_eq!(config.appearance.dock_shape, shape);
        }
        assert!(!config.press_dock_key(&Action::Lock));
    }

    #[test]
    fn the_theme_key_goes_back_where_it_came_from() {
        let mut config = config();
        let is_dark = |id: &str| id == "midnight" || id == "graphite";
        config.appearance.theme = "midnight".into();
        config.press_theme_key(true, is_dark);
        assert_eq!(config.appearance.theme, "frost");
        config.press_theme_key(false, is_dark);
        assert_eq!(config.appearance.theme, "midnight");
    }

    #[test]
    fn every_action_has_a_bundled_glyph() {
        for action in Action::library() {
            assert!(icons::GLYPHS.iter().any(|(n, _)| *n == action.icon()), "{}", action.slug());
        }
        assert_eq!(icons::asset("icons/actions/moon.svg").map(|b| b.starts_with(b"<svg")), Some(true));
        assert!(icons::asset("icons/solar/moon.svg").is_none());
    }
}
