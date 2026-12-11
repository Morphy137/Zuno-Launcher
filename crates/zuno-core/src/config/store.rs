//! Local config file (`%APPDATA%\Zuno\config.json`) with atomic writes and portable export/import.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{Config, ConfigError, PathEnv, parse};
use crate::fsutil::{FileLock, write_atomic};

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

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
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
        // Best effort: if the move fails, `edit` refuses to replace the broken file.
        let backup = move_aside(path).unwrap_or_else(|_| backup_name(path, 0));
        Loaded { config: Config::default(), status: LoadStatus::Recovered { backup, reason } }
    }

    /// Replaces the file with `config` (import, reset). Edits go through [`Self::edit`] instead,
    /// which never drops a change another Zuno process wrote meanwhile.
    pub fn save(&self, config: &Config) -> Result<(), ConfigError> {
        let _lock = FileLock::acquire(&self.path());
        self.write(config)
    }

    fn write(&self, config: &Config) -> Result<(), ConfigError> {
        fs::create_dir_all(&self.dir)?;
        Ok(write_atomic(&self.path(), &serde_json::to_vec_pretty(config)?)?)
    }

    /// Read-modify-write, safe while another process (a second Zuno, the user's editor) edits
    /// the same file: under a cross-process lock, `config` is first refreshed from the file, then
    /// `f` runs on it and the result is written atomically if it changed. A file written by a
    /// newer Zuno is never overwritten: the change then only lives in memory. A file that cannot
    /// be read (a syntax error, a permission problem) is first moved aside to a
    /// `config.invalid-<time>.json` backup, like [`Self::load`] does, and `config` is written in
    /// its place; if it cannot be moved aside it is left alone and the change lives in memory.
    ///
    /// Returns `f`'s result and whether the file was written.
    pub fn edit<R>(&self, config: &mut Config, f: impl FnOnce(&mut Config) -> R) -> (R, Result<bool, ConfigError>) {
        let _lock = FileLock::acquire(&self.path());
        let mut refusal = None;
        match fs::read_to_string(self.path()).map_err(ConfigError::from).and_then(|text| parse(&text)) {
            Ok(fresh) => *config = fresh,
            Err(e @ ConfigError::NewerVersion { .. }) => refusal = Some(e),
            Err(ConfigError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
            // Unreadable: keep it as a backup, then write ours. If it cannot be kept, leave it.
            Err(_) => refusal = move_aside(&self.path()).err().map(ConfigError::Io),
        }
        let before = config.clone();
        let result = f(config);
        if let Some(refusal) = refusal {
            return (result, Err(refusal));
        }
        if *config == before && self.path().exists() {
            return (result, Ok(false));
        }
        (result, self.write(config).map(|()| true))
    }

    /// Writes `config` to `dest` with paths contracted to environment variables.
    pub fn export(config: &Config, dest: &Path, env: &PathEnv) -> Result<(), ConfigError> {
        Ok(write_atomic(dest, &serde_json::to_vec_pretty(&config.to_portable(env))?)?)
    }

    /// Reads an exported (or plain) config file and expands its paths for this PC.
    pub fn import(src: &Path, env: &PathEnv) -> Result<Config, ConfigError> {
        Ok(parse(&fs::read_to_string(src)?)?.from_portable(env))
    }
}

/// `config.invalid-<unix seconds>.json` next to `path`; `attempt` > 0 adds a counter.
fn backup_name(path: &Path, attempt: u32) -> PathBuf {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let counter = if attempt == 0 { String::new() } else { format!("-{attempt}") };
    path.with_file_name(format!("{stem}.invalid-{secs}{counter}.json"))
}

/// Moves an unusable file to a backup name that no earlier backup uses, so a second failure
/// never overwrites the first. Returns the backup's path.
fn move_aside(path: &Path) -> std::io::Result<PathBuf> {
    let backup = (0..).map(|attempt| backup_name(path, attempt)).find(|candidate| !candidate.exists());
    let backup = backup.expect("unbounded range");
    fs::rename(path, &backup)?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{CURRENT_VERSION, tests::sample},
        fsutil::TempDir,
    };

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
        let LoadStatus::Recovered { backup, .. } = loaded.status else { unreachable!() };
        assert_eq!(fs::read_to_string(backup).unwrap(), "{ not json");
    }

    fn backups(dir: &Path) -> Vec<PathBuf> {
        let mut found: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains(".invalid-")))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn a_second_corrupt_file_does_not_overwrite_the_first_backup() {
        let tmp = TempDir::new("corrupt-twice");
        let store = ConfigStore::new(&tmp.0);
        for text in ["{ first", "{ second"] {
            fs::write(store.path(), text).unwrap();
            assert!(matches!(store.load().status, LoadStatus::Recovered { .. }));
        }
        let contents: Vec<_> = backups(&tmp.0).iter().map(|p| fs::read_to_string(p).unwrap()).collect();
        assert_eq!(contents.len(), 2);
        assert!(contents.contains(&"{ first".to_string()) && contents.contains(&"{ second".to_string()));
    }

    #[test]
    fn edit_backs_up_an_unreadable_file_before_replacing_it() {
        let tmp = TempDir::new("edit-corrupt");
        let store = ConfigStore::new(&tmp.0);
        fs::write(store.path(), "{ half a file").unwrap();
        let mut config = Config::default();
        let (_, saved) = store.edit(&mut config, |c| c.hide_app("A"));
        assert!(saved.unwrap());
        let kept = backups(&tmp.0);
        assert_eq!(kept.len(), 1);
        assert_eq!(fs::read_to_string(&kept[0]).unwrap(), "{ half a file");
        assert!(store.load().config.is_hidden("A"));
        // A second broken file is kept too.
        fs::write(store.path(), "not json either").unwrap();
        let (_, saved) = store.edit(&mut config, |c| c.hide_app("B"));
        assert!(saved.unwrap());
        assert_eq!(backups(&tmp.0).len(), 2);
    }

    #[test]
    fn edit_leaves_a_file_it_cannot_move_aside() {
        let tmp = TempDir::new("edit-stuck");
        let store = ConfigStore::new(&tmp.0);
        fs::write(store.path(), "{ broken").unwrap();
        // Holding the file open without sharing makes the rename fail on Windows.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _held = fs::OpenOptions::new().read(true).share_mode(0).open(store.path()).unwrap();
            let mut config = Config::default();
            let (_, saved) = store.edit(&mut config, |c| c.hide_app("A"));
            assert!(saved.is_err());
            assert!(config.is_hidden("A"));
        }
        assert_eq!(fs::read_to_string(store.path()).ok().as_deref(), Some("{ broken"));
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
    fn edit_keeps_changes_written_by_another_process() {
        let tmp = TempDir::new("edit");
        let store = ConfigStore::new(&tmp.0);
        let mut ours = Config::default();
        store.save(&ours).unwrap();
        // The other process hides an app; our stale copy pins one.
        let mut theirs = store.load().config;
        theirs.hidden_apps.push("Other.App".into());
        store.save(&theirs).unwrap();
        let (_, saved) = store.edit(&mut ours, |c| c.create_set("Work"));
        assert!(saved.unwrap());
        let on_disk = store.load().config;
        assert_eq!(on_disk.hidden_apps, vec!["Other.App".to_string()]);
        assert_eq!(on_disk.sets.len(), 1);
        assert_eq!(ours, on_disk);
        // Nothing changed: nothing written.
        let (_, saved) = store.edit(&mut ours, |_| ());
        assert!(!saved.unwrap());
    }

    #[test]
    fn edit_never_overwrites_a_newer_file() {
        let tmp = TempDir::new("edit-newer");
        let store = ConfigStore::new(&tmp.0);
        let newer = format!(r#"{{ "version": {} }}"#, CURRENT_VERSION + 1);
        fs::write(store.path(), &newer).unwrap();
        let mut config = Config::default();
        let (_, saved) = store.edit(&mut config, |c| c.hide_app("A"));
        assert!(saved.is_err());
        assert!(config.is_hidden("A"));
        assert_eq!(fs::read_to_string(store.path()).unwrap(), newer);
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
        let crate::config::Pinned::Item(first) = &imported.pinned[0] else { panic!("first pin is an item") };
        assert_eq!(
            first.target,
            crate::config::Target::Win32App {
                path: r"C:\Users\bob\AppData\Local\Programs\Code\Code.exe".into(),
                args: Some("--new-window".into()),
            }
        );
    }
}
