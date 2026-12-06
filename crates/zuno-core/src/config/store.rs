//! Local config file (`%APPDATA%\Zuno\config.json`) with atomic writes and portable export/import.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use super::{Config, ConfigError, PathEnv, parse};

const FILE_NAME: &str = "config.json";

/// How the config was obtained, so the app can warn the user and avoid clobbering a file.
#[derive(Clone, Debug, PartialEq)]
pub enum LoadStatus {
    Loaded,
    /// No file yet (first run): defaults.
    Missing,
    /// The file was unreadable; it was moved aside to `backup` and defaults are used.
    Recovered {
        backup: PathBuf,
        reason: String,
    },
    /// Written by a newer Zuno: defaults are used and the file must not be overwritten.
    Newer {
        found: u32,
    },
}

impl LoadStatus {
    pub fn allows_save(&self) -> bool {
        !matches!(self, Self::Newer { .. })
    }
}

#[derive(Debug)]
pub struct Loaded {
    pub config: Config,
    pub status: LoadStatus,
}

#[derive(Clone, Debug)]
pub struct ConfigStore {
    dir: PathBuf,
}

impl ConfigStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `%APPDATA%\Zuno`.
    pub fn default_dir() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("Zuno"))
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE_NAME)
    }

    /// Never fails: falls back to defaults and reports why in [`Loaded::status`].
    pub fn load(&self) -> Loaded {
        let path = self.path();
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Loaded { config: Config::default(), status: LoadStatus::Missing };
            }
            Err(e) => return self.recover(&path, e.to_string()),
        };
        match parse(&text) {
            Ok(config) => Loaded { config, status: LoadStatus::Loaded },
            Err(ConfigError::NewerVersion { found }) => {
                Loaded { config: Config::default(), status: LoadStatus::Newer { found } }
            }
            Err(e) => self.recover(&path, e.to_string()),
        }
    }

    fn recover(&self, path: &Path, reason: String) -> Loaded {
        let backup = path.with_extension("invalid.json");
        // Best effort: if the rename fails the next save simply replaces the broken file.
        let _ = fs::rename(path, &backup);
        Loaded { config: Config::default(), status: LoadStatus::Recovered { backup, reason } }
    }

    pub fn save(&self, config: &Config) -> Result<(), ConfigError> {
        fs::create_dir_all(&self.dir)?;
        write_atomic(&self.path(), &serde_json::to_vec_pretty(config)?)
    }

    /// Writes `config` to `dest` with paths contracted to environment variables.
    pub fn export(config: &Config, dest: &Path, env: &PathEnv) -> Result<(), ConfigError> {
        write_atomic(dest, &serde_json::to_vec_pretty(&config.to_portable(env))?)
    }

    /// Reads an exported (or plain) config file and expands its paths for this PC.
    pub fn import(src: &Path, env: &PathEnv) -> Result<Config, ConfigError> {
        Ok(parse(&fs::read_to_string(src)?)?.from_portable(env))
    }
}

/// Writes to a sibling temp file, flushes it to disk, then renames it over `dest`, so a crash
/// never leaves a truncated config behind (`fs::rename` replaces the target on Windows).
fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    let tmp = dest.with_extension("tmp");
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CURRENT_VERSION, tests::sample};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let dir = std::env::temp_dir().join(format!("zuno-core-{tag}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn save_then_load_round_trips() {
        let tmp = TempDir::new("roundtrip");
        let store = ConfigStore::new(tmp.0.join("Zuno"));
        assert_eq!(store.load().status, LoadStatus::Missing);
        store.save(&sample()).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.status, LoadStatus::Loaded);
        assert_eq!(loaded.config, sample());
        assert!(!store.path().with_extension("tmp").exists());
    }

    #[test]
    fn corrupt_file_is_moved_aside() {
        let tmp = TempDir::new("corrupt");
        let store = ConfigStore::new(&tmp.0);
        fs::write(store.path(), "{ not json").unwrap();
        let loaded = store.load();
        assert!(matches!(loaded.status, LoadStatus::Recovered { .. }));
        assert_eq!(loaded.config, Config::default());
        assert!(store.path().with_extension("invalid.json").exists());
    }

    #[test]
    fn newer_file_is_not_overwritable() {
        let tmp = TempDir::new("newer");
        let store = ConfigStore::new(&tmp.0);
        fs::write(store.path(), format!(r#"{{ "version": {} }}"#, CURRENT_VERSION + 1)).unwrap();
        let loaded = store.load();
        assert!(!loaded.status.allows_save());
        assert!(store.path().exists());
    }

    #[test]
    fn export_import_rewrites_paths() {
        let tmp = TempDir::new("export");
        let file = tmp.0.join("zuno-export.json");
        let ana = PathEnv::from_pairs([("LOCALAPPDATA".into(), r"C:\Users\ana\AppData\Local".into())]);
        let bob = PathEnv::from_pairs([("LOCALAPPDATA".into(), r"C:\Users\bob\AppData\Local".into())]);
        ConfigStore::export(&sample(), &file, &ana).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains(r"%LOCALAPPDATA%\\Programs"));
        let imported = ConfigStore::import(&file, &bob).unwrap();
        assert_eq!(
            imported.pinned[0].target,
            crate::config::Target::Win32App {
                path: r"C:\Users\bob\AppData\Local\Programs\Code\Code.exe".into(),
                args: Some("--new-window".into()),
            }
        );
    }
}
