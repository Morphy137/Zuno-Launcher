//! User configuration: schema, migrations, local storage and portable export/import.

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
    // Future steps go here as `if found < N { ... }`, each rewriting `value` from N-1 to N.
    if let Some(obj) = value.as_object_mut() {
        obj.insert("version".into(), CURRENT_VERSION.into());
    }
    Ok(value)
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
                win32(r"C:\Users\ana\AppData\Local\Programs\Code\Code.exe"),
                Item {
                    id: "calc".into(),
                    name: "Calculator".into(),
                    target: Target::StoreApp { aumid: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into() },
                },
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
        assert_eq!(
            imported.pinned[0].target,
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
