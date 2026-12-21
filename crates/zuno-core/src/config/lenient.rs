//! Tolerant reading of the config. A value this build cannot use (an unknown enum value, an
//! invalid date, a widget kind from a newer Zuno) must neither make the file unreadable nor be
//! erased by the next save:
//!
//! - a bad scalar field falls back to its default ([`repair`], [`tolerant`]);
//! - a list entry that still cannot be read is left out of the typed config and its raw JSON is
//!   kept in [`Unparsed`], which writes it back where it was ([`Unparsed::merge_into`]).

use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::widgets::{
    self, DesktopWidget, Subscription,
    games::{self, Reminder},
    zuno_actions::Key,
};

use super::{Item, Pinned, Set};

/// `value` as a `T`, or `None`. Nothing is repaired.
pub(crate) fn strict<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

/// `value` as a `T`; when that fails, scalar fields (strings, numbers, booleans, null) that make
/// it fail are dropped one by one so the type's own defaults apply. Arrays and objects are never
/// dropped (they hold data) and the `keep` keys (a tag such as `kind`) always stay, so a value
/// that is wrong anywhere else is `None`. Needs a `T` that defaults its missing fields.
pub(crate) fn repair<T: DeserializeOwned>(value: &Value, keep: &[&str]) -> Option<T> {
    if let Some(parsed) = strict(value) {
        return Some(parsed);
    }
    let object = value.as_object()?;
    let is_scalar = |key: &str, v: &Value| !keep.contains(&key) && !v.is_array() && !v.is_object();
    let mut fixed: Map<String, Value> =
        object.iter().filter(|(k, v)| !is_scalar(k, v)).map(|(k, v)| (k.clone(), v.clone())).collect();
    strict::<T>(&Value::Object(fixed.clone()))?;
    for (key, v) in object.iter().filter(|(k, v)| is_scalar(k, v)) {
        fixed.insert(key.clone(), v.clone());
        if strict::<T>(&Value::Object(fixed.clone())).is_none() {
            fixed.remove(key);
        }
    }
    strict(&Value::Object(fixed))
}

/// A section or option that falls back to its default (after dropping its bad fields) instead of
/// making the whole file unreadable.
pub(crate) fn tolerant<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    Ok(repair(&Value::deserialize(deserializer)?, &[]).unwrap_or_default())
}

/// A list read entry by entry with `parse`; entries it refuses are left out (see [`Unparsed`] for
/// how they survive a save). Anything but an array reads as empty.
pub(crate) fn list<'de, D, T>(deserializer: D, parse: fn(&Value) -> Option<T>) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Value::deserialize(deserializer)?;
    Ok(raw.as_array().map(|entries| entries.iter().filter_map(parse).collect()).unwrap_or_default())
}

/// [`list`] of entries that must parse exactly.
pub(crate) fn strict_list<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    list(deserializer, strict)
}

/// Where in the file a list sits, so an entry kept raw goes back into the same list.
#[derive(Clone, Debug, PartialEq)]
enum Slot {
    Pinned,
    Sets,
    SetItems(String),
    Widgets,
    SubscriptionEntries,
    ZunoKeys,
    Games,
    Reminders(String),
    DesktopWidgets,
}

#[derive(Clone, Debug, PartialEq)]
struct Kept {
    slot: Slot,
    /// Position in the list as read.
    index: usize,
    value: Value,
}

/// List entries this build could not read, as raw JSON, written back unchanged on save so a
/// newer build, or the user fixing a typo, finds them again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unparsed(Vec<Kept>);

impl Unparsed {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The entries of `root` (a migrated config) that [`Config`](super::Config) leaves out.
    pub(crate) fn collect(root: &Value) -> Self {
        let mut kept = Vec::new();
        scan(&mut kept, Slot::Pinned, root.get("pinned"), |v| strict::<Pinned>(v).is_some());
        for set in scan(&mut kept, Slot::Sets, root.get("sets"), |v| strict::<Set>(v).is_some()) {
            if let Some(id) = set.get("id").and_then(Value::as_str) {
                scan(&mut kept, Slot::SetItems(id.into()), set.get("items"), |v| strict::<Item>(v).is_some());
            }
        }
        let mut seen = Vec::new();
        let widgets = root.get("widgets").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        for (index, value) in widgets.iter().enumerate() {
            let Some(widget) = widgets::parse_widget(value) else {
                kept.push(Kept { slot: Slot::Widgets, index, value: value.clone() });
                continue;
            };
            if seen.contains(&widget.kind()) {
                continue;
            }
            seen.push(widget.kind());
            match value.get("kind").and_then(Value::as_str) {
                Some("subscriptions") => {
                    scan(&mut kept, Slot::SubscriptionEntries, value.get("entries"), |v| {
                        strict::<Subscription>(v).is_some()
                    });
                }
                Some("zunoActions") => {
                    scan(&mut kept, Slot::ZunoKeys, value.get("keys"), |v| strict::<Key>(v).is_some());
                }
                Some("gameReminders") => {
                    for game in scan(&mut kept, Slot::Games, value.get("games"), |v| games::parse_game(v).is_some()) {
                        if let Some(id) = game.get("id").and_then(Value::as_str) {
                            scan(&mut kept, Slot::Reminders(id.into()), game.get("reminders"), |v| {
                                strict::<Reminder>(v).is_some()
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        scan(&mut kept, Slot::DesktopWidgets, root.get("desktopWidgets"), |v| strict::<DesktopWidget>(v).is_some());
        Self(kept)
    }

    /// Puts the kept entries back into `config`, the serialized [`Config`](super::Config). An
    /// entry whose list is gone (its widget or set was removed) is dropped with it.
    pub(crate) fn merge_into(&self, config: &mut Value) {
        for kept in &self.0 {
            if let Some(list) = locate(config, &kept.slot) {
                list.insert(kept.index.min(list.len()), kept.value.clone());
            }
        }
    }

    /// Without what stays on this PC (entries of the desktop widgets), for an export.
    pub(crate) fn portable(&self) -> Self {
        Self(self.0.iter().filter(|k| k.slot != Slot::DesktopWidgets).cloned().collect())
    }
}

/// Records the entries of `array` that `reads` refuses and returns the ones it accepts.
fn scan<'a>(
    kept: &mut Vec<Kept>,
    slot: Slot,
    array: Option<&'a Value>,
    reads: impl Fn(&Value) -> bool,
) -> Vec<&'a Value> {
    let mut accepted = Vec::new();
    for (index, value) in array.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default().iter().enumerate() {
        if reads(value) {
            accepted.push(value);
        } else {
            kept.push(Kept { slot: slot.clone(), index, value: value.clone() });
        }
    }
    accepted
}

fn widget_mut<'a>(config: &'a mut Value, kind: &str) -> Option<&'a mut Value> {
    config.get_mut("widgets")?.as_array_mut()?.iter_mut().find(|w| w.get("kind").and_then(Value::as_str) == Some(kind))
}

fn entry_mut<'a>(array: Option<&'a mut Value>, id: &str) -> Option<&'a mut Value> {
    array?.as_array_mut()?.iter_mut().find(|e| e.get("id").and_then(Value::as_str) == Some(id))
}

fn locate<'a>(config: &'a mut Value, slot: &Slot) -> Option<&'a mut Vec<Value>> {
    match slot {
        Slot::Pinned => config.get_mut("pinned")?.as_array_mut(),
        Slot::Sets => config.get_mut("sets")?.as_array_mut(),
        Slot::SetItems(set) => entry_mut(config.get_mut("sets"), set)?.get_mut("items")?.as_array_mut(),
        Slot::Widgets => config.get_mut("widgets")?.as_array_mut(),
        Slot::SubscriptionEntries => widget_mut(config, "subscriptions")?.get_mut("entries")?.as_array_mut(),
        Slot::ZunoKeys => widget_mut(config, "zunoActions")?.get_mut("keys")?.as_array_mut(),
        Slot::Games => widget_mut(config, "gameReminders")?.get_mut("games")?.as_array_mut(),
        Slot::Reminders(game) => {
            let games = widget_mut(config, "gameReminders")?.get_mut("games");
            entry_mut(games, game)?.get_mut("reminders")?.as_array_mut()
        }
        // Left out of the file while empty.
        Slot::DesktopWidgets => {
            config.as_object_mut()?.entry("desktopWidgets").or_insert_with(|| Value::Array(Vec::new())).as_array_mut()
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        config::{Config, ConfigStore, General, HiddenStyle, parse},
        fsutil::TempDir,
        i18n::LanguagePref,
        widgets::Widget,
    };

    fn raw(config: &Config) -> Value {
        serde_json::to_value(config).unwrap()
    }

    /// A config whose `widgets` hold entries this build cannot all read.
    fn awkward() -> Value {
        json!({
            "version": 9,
            "widgets": [
                { "kind": "media" },
                { "kind": "weather", "city": "Lima" },
                { "kind": "subscriptions", "entries": [
                    { "id": "a", "name": "A", "date": "2026-01-05" },
                    { "id": "b", "name": "B", "date": "2026-02-30" },
                    { "id": "c", "name": "C", "date": "2026-03-05", "repeat": "fortnightly" }
                ] },
                { "kind": "gameReminders", "rotateSeconds": "fast", "games": [
                    { "id": "game-1", "name": "G", "region": "mars", "dailyReset": "noon", "reminders": [
                        { "id": "r-1", "name": "Ok", "schedule": { "type": "daily" } },
                        { "id": "r-2", "name": "Future", "schedule": { "type": "lunar" } },
                        { "id": "r-3", "name": "Bad date", "schedule": { "type": "every", "days": 3, "next": "2026-02-30" } }
                    ] },
                    "not a game"
                ] }
            ]
        })
    }

    #[test]
    fn unreadable_entries_survive_a_round_trip_unchanged() {
        let input = awkward();
        let config = parse(&input.to_string()).unwrap();
        // Only what this build understands is typed...
        assert_eq!(config.widgets.len(), 3);
        let Widget::Subscriptions { entries, .. } = &config.widgets[1] else { panic!("subscriptions") };
        assert_eq!(entries.len(), 1, "the invalid date and repeat drop out of the typed list: {entries:?}");
        // ...but everything is written back, in place.
        let out = raw(&config);
        let widgets = out["widgets"].as_array().unwrap();
        assert_eq!(widgets.len(), 4);
        assert_eq!(widgets[1], input["widgets"][1], "the unknown kind keeps its place");
        assert_eq!(widgets[2]["entries"][0]["id"], "a");
        assert_eq!(widgets[2]["entries"][1], input["widgets"][2]["entries"][1]);
        assert_eq!(widgets[2]["entries"][2], input["widgets"][2]["entries"][2]);
        let games = &widgets[3]["games"];
        assert_eq!(games[1], "not a game");
        assert_eq!(games[0]["reminders"][1], input["widgets"][3]["games"][0]["reminders"][1]);
        assert_eq!(games[0]["reminders"][2], input["widgets"][3]["games"][0]["reminders"][2]);
        assert_eq!(games[0]["reminders"].as_array().unwrap().len(), 3);
        // Stable: reading what was written changes nothing.
        assert_eq!(raw(&parse(&out.to_string()).unwrap()), out);
    }

    #[test]
    fn a_bad_scalar_falls_back_to_its_default_without_dropping_the_widget() {
        let config = parse(&awkward().to_string()).unwrap();
        let games = config.game_reminders().expect("the widget is still there");
        assert_eq!(games.rotate_seconds, 8);
        assert_eq!(games.games.len(), 1);
        let game = &games.games[0];
        assert_eq!((game.region, game.daily_reset), (Default::default(), 240));
        assert_eq!(game.reminders.len(), 1);
    }

    #[test]
    fn edit_keeps_entries_it_cannot_read() {
        let tmp = TempDir::new("edit-unparsed");
        let store = ConfigStore::new(&tmp.0);
        std::fs::write(store.path(), awkward().to_string()).unwrap();
        let mut config = store.load().config;
        let (_, saved) = store.edit(&mut config, |c| c.hide_app("App"));
        assert!(saved.unwrap());
        let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(store.path()).unwrap()).unwrap();
        assert_eq!(on_disk["widgets"][1], json!({ "kind": "weather", "city": "Lima" }));
        assert_eq!(on_disk["widgets"][2]["entries"][1]["date"], "2026-02-30");
        assert_eq!(on_disk["hiddenApps"], json!(["App"]));
    }

    #[test]
    fn removing_a_widget_drops_the_entries_kept_for_it() {
        let mut config = parse(&awkward().to_string()).unwrap();
        config.widgets.retain(|w| !matches!(w, Widget::Subscriptions { .. }));
        let out = raw(&config);
        let kinds: Vec<_> = out["widgets"].as_array().unwrap().iter().map(|w| w["kind"].clone()).collect();
        assert_eq!(kinds, ["media", "weather", "gameReminders"]);
    }

    #[test]
    fn unknown_enum_values_reset_only_that_option() {
        let config = parse(
            &json!({
                "general": { "language": "klingon", "hotkey": "ctrl+alt+k" },
                "dock": { "hiddenStyle": "vanish", "hotkey": "ctrl+alt+j", "tooltipStyle": "capsule" },
                "hub": "broken",
                "pinned": [
                    { "type": "item", "id": "a", "name": "A", "target": { "kind": "folder", "path": "C:\\a" } },
                    { "type": "item", "id": "t", "name": "T", "target": { "kind": "teleport", "to": "mars" } }
                ],
                "sets": [ { "id": "s", "name": "S", "items": [
                    { "id": "x", "name": "X", "target": { "kind": "hologram" } },
                    { "id": "y", "name": "Y", "target": { "kind": "script", "path": "D:\\y.ps1" } }
                ] } ]
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(config.general, General { hotkey: "ctrl+alt+k".into(), ..General::default() });
        assert_eq!(config.general.language, LanguagePref::System);
        assert_eq!(config.dock.hidden_style, HiddenStyle::MicroNotch);
        assert_eq!(config.dock.hotkey, "ctrl+alt+j", "the rest of the dock survives");
        assert_eq!(config.dock.tooltip_style, crate::config::TooltipStyle::Capsule);
        assert_eq!((config.pinned.len(), config.sets[0].items.len()), (1, 1));
        let out = raw(&config);
        assert_eq!(out["pinned"][1]["target"]["kind"], "teleport");
        assert_eq!(out["sets"][0]["items"][0]["target"]["kind"], "hologram");
    }

    #[test]
    fn exports_leave_out_what_stays_on_this_pc() {
        let config = Config {
            unparsed: Unparsed::collect(&json!({
                "widgets": [],
                "desktopWidgets": [ { "kind": "hologram" } ],
                "pinned": [ { "type": "item", "id": "t", "name": "T", "target": { "kind": "teleport" } } ]
            })),
            ..Config::default()
        };
        let out = serde_json::to_value(config.to_portable(&crate::config::PathEnv::default())).unwrap();
        assert!(out.get("desktopWidgets").is_none());
        assert_eq!(out["pinned"].as_array().unwrap().len(), 1);
    }
}
