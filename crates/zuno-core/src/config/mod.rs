//! User configuration: schema, migrations, local storage and portable export/import.

mod edit;
mod portable;
mod schema;
mod store;

use std::fmt;

pub use portable::PathEnv;
pub use schema::*;
pub use store::{ConfigStore, LoadStatus, Loaded};

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Parse(serde_json::Error),
    /// Written by a newer Zuno; loading it would silently drop settings.
    NewerVersion {
        found: u32,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "config i/o error: {e}"),
            Self::Parse(e) => write!(f, "invalid config: {e}"),
            Self::NewerVersion { found } => {
                write!(f, "config version {found} is newer than supported version {CURRENT_VERSION}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for ConfigError {
    fn from(e: serde_json::Error) -> Self {
        Self::Parse(e)
    }
}

/// Parses config JSON of any supported version into the current schema.
pub fn parse(json: &str) -> Result<Config, ConfigError> {
    let value = migrate(serde_json::from_str(json)?)?;
    Ok(serde_json::from_value(value)?)
}

/// Upgrades raw config JSON step by step to [`CURRENT_VERSION`]. A file without a version is
/// treated as version 1.
fn migrate(mut value: serde_json::Value) -> Result<serde_json::Value, ConfigError> {
    let found = value.get("version").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    if found > CURRENT_VERSION {
        return Err(ConfigError::NewerVersion { found });
    }
    if found < 2 {
        migrate_v1_to_v2(&mut value);
    }
    // Future steps go here as `if found < N { ... }`, each rewriting `value` from N-1 to N.
    if let Some(obj) = value.as_object_mut() {
        obj.insert("version".into(), CURRENT_VERSION.into());
    }
    Ok(value)
}

/// v1 pinned a plain list of items; v2 mixes items and sets, so each entry gets a `type` tag.
fn migrate_v1_to_v2(value: &mut serde_json::Value) {
    let Some(pinned) = value.get_mut("pinned").and_then(|p| p.as_array_mut()) else { return };
    for entry in pinned {
        if let Some(obj) = entry.as_object_mut() {
            obj.entry("type").or_insert_with(|| "item".into());
        }
    }
}

impl Config {
    /// Copy with every path contracted to environment variables, for export.
    pub fn to_portable(&self, env: &PathEnv) -> Self {
        let mut out = self.clone();
        out.paths_mut().for_each(|p| *p = env.contract(p));
        out
    }

    /// Copy with every `%VAR%` path expanded for this PC, after import.
    pub fn from_portable(&self, env: &PathEnv) -> Self {
        let mut out = self.clone();
        out.paths_mut().for_each(|p| *p = env.expand(p));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::LanguagePref;

    pub(crate) fn sample() -> Config {
        let win32 = |path: &str| Item {
            id: path.into(),
            name: "App".into(),
            target: Target::Win32App { path: path.into(), args: Some("--new-window".into()) },
        };
        Config {
            general: General { language: LanguagePref::Es, ..General::default() },
            pinned: vec![
                Pinned::Item(win32(r"C:\Users\ana\AppData\Local\Programs\Code\Code.exe")),
                Pinned::Item(Item {
                    id: "calc".into(),
                    name: "Calculator".into(),
                    target: Target::StoreApp { aumid: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into() },
                }),
                Pinned::Set { set_id: "work".into() },
            ],
            sets: vec![Set {
                id: "work".into(),
                name: "Work".into(),
                items: vec![
                    Item {
                        id: "docs".into(),
                        name: "Docs".into(),
                        target: Target::Folder { path: r"C:\Users\ana\Documents".into() },
                    },
                    Item {
                        id: "s".into(),
                        name: "Sync".into(),
                        target: Target::Script { path: r"D:\sync.ps1".into() },
                    },
                ],
            }],
            ..Config::default()
        }
    }

    #[test]
    fn json_round_trip() {
        let cfg = sample();
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        assert_eq!(parse(&json).unwrap(), cfg);
    }

    #[test]
    fn missing_fields_take_defaults() {
        let cfg = parse(r#"{ "general": { "language": "en" } }"#).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(cfg.general.language, LanguagePref::En);
        assert_eq!(cfg.general.hotkey, General::default().hotkey);
        assert_eq!(cfg.dock, DockConfig::default());
    }

    #[test]
    fn migrates_v1_pinned_items_to_tagged_entries() {
        let v1 = r#"{
            "version": 1,
            "general": { "language": "es", "hotkey": "ctrl+alt+x" },
            "pinned": [
                { "id": "a", "name": "A", "target": { "kind": "folder", "path": "C:\\a" } },
                { "id": "b", "name": "B", "target": { "kind": "storeApp", "aumid": "B_x!App" } }
            ],
            "sets": [ { "id": "s", "name": "S", "items": [] } ]
        }"#;
        let cfg = parse(v1).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(cfg.general.hotkey, "ctrl+alt+x");
        assert_eq!(cfg.pinned.len(), 2);
        assert!(
            matches!(&cfg.pinned[0], Pinned::Item(i) if i.id == "a" && i.target == Target::Folder { path: r"C:\a".into() })
        );
        assert!(matches!(&cfg.pinned[1], Pinned::Item(i) if i.id == "b"));
        assert_eq!(cfg.sets.len(), 1);
        // Fields new in v2 take their defaults.
        assert_eq!(cfg.hub, HubConfig::default());
        // A migrated config is stable: it re-parses to itself.
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn versionless_files_are_treated_as_v1() {
        let cfg = parse(r#"{ "pinned": [ { "id": "a", "name": "A", "target": { "kind": "folder", "path": "x" } } ] }"#)
            .unwrap();
        assert!(matches!(&cfg.pinned[0], Pinned::Item(_)));
    }

    #[test]
    fn v2_pinned_entries_round_trip_with_sets() {
        let json = serde_json::to_value(sample()).unwrap();
        assert_eq!(json["pinned"][2], serde_json::json!({ "type": "set", "setId": "work" }));
        assert_eq!(json["pinned"][0]["type"], "item");
    }

    #[test]
    fn hub_defaults_match_the_v1_design() {
        let hub = HubConfig::default();
        assert!(hub.widgets_open);
        assert!(!hub.pinned.collapsed && hub.recent.collapsed && hub.all_apps.collapsed);
        assert!([hub.pinned, hub.recent, hub.running_sets, hub.all_apps].iter().all(|s| s.visible));
    }

    #[test]
    fn rejects_newer_versions() {
        let err = parse(&format!(r#"{{ "version": {} }}"#, CURRENT_VERSION + 1)).unwrap_err();
        assert!(matches!(err, ConfigError::NewerVersion { .. }));
    }

    #[test]
    fn portable_paths_move_between_pcs() {
        let ana = PathEnv::from_pairs([
            ("USERPROFILE".into(), r"C:\Users\ana".into()),
            ("LOCALAPPDATA".into(), r"C:\Users\ana\AppData\Local".into()),
        ]);
        let bob = PathEnv::from_pairs([
            ("USERPROFILE".into(), r"E:\Home\bob".into()),
            ("LOCALAPPDATA".into(), r"E:\Home\bob\AppData\Local".into()),
        ]);
        let exported = sample().to_portable(&ana);
        let paths: Vec<String> = exported.clone().paths_mut().map(|p| p.clone()).collect();
        assert_eq!(paths, [r"%LOCALAPPDATA%\Programs\Code\Code.exe", r"%USERPROFILE%\Documents", r"D:\sync.ps1"]);

        let imported = exported.from_portable(&bob);
        let Pinned::Item(first) = &imported.pinned[0] else { panic!("first pin is an item") };
        assert_eq!(
            first.target,
            Target::Win32App {
                path: r"E:\Home\bob\AppData\Local\Programs\Code\Code.exe".into(),
                args: Some("--new-window".into()),
            }
        );
        // Store apps travel by AUMID, untouched.
        assert_eq!(imported.pinned[1], sample().pinned[1]);
        assert_eq!(imported.sets[0].items[0].target, Target::Folder { path: r"E:\Home\bob\Documents".into() });
    }
}
