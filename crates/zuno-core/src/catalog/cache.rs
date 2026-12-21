//! On-disk catalog cache in `%LOCALAPPDATA%\Zuno`: `catalog.json` plus `icons/`. The app loads it
//! instantly at start; a helper process reconciles it with a fresh scan in the background.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::model::CatalogApp;
use crate::fsutil::{FileLock, write_atomic};

/// Bump when the cache format or the icon extraction changes: an older or newer file is
/// discarded and every icon is extracted again under new file names.
pub const SCHEMA_VERSION: u32 = 2;

pub const ICON_SIZES: [u32; 2] = [32, 64];

/// Background an icon file is drawn for. Only packaged apps with a dark-glyph asset have a
/// light file; the icon route falls back to the dark one otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconScheme {
    Dark,
    Light,
}

impl IconScheme {
    const fn suffix(self) -> &'static str {
        match self {
            Self::Dark => "",
            Self::Light => "-light",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema: u32,
    pub apps: Vec<CatalogApp>,
}

impl Snapshot {
    pub fn new(apps: Vec<CatalogApp>) -> Self {
        Self { schema: SCHEMA_VERSION, apps }
    }
}

#[derive(Clone, Debug)]
pub struct CatalogCache {
    dir: PathBuf,
}

impl CatalogCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `%LOCALAPPDATA%\Zuno`.
    pub fn default_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Zuno"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn catalog_path(&self) -> PathBuf {
        self.dir.join("catalog.json")
    }

    pub fn icons_dir(&self) -> PathBuf {
        self.dir.join("icons")
    }

    pub fn icon_path(&self, stem: &str, size: u32, scheme: IconScheme) -> PathBuf {
        self.icons_dir().join(icon_file(stem, size, scheme))
    }

    /// Empty when there is no cache, it is unreadable, or its schema version differs.
    pub fn load(&self) -> Snapshot {
        let Ok(text) = fs::read_to_string(self.catalog_path()) else { return Snapshot::new(Vec::new()) };
        match serde_json::from_str::<Snapshot>(&text) {
            Ok(snapshot) if snapshot.schema == SCHEMA_VERSION => snapshot,
            _ => Snapshot::new(Vec::new()),
        }
    }

    pub fn save(&self, snapshot: &Snapshot) -> std::io::Result<()> {
        let _lock = FileLock::acquire(&self.catalog_path());
        fs::create_dir_all(self.icons_dir())?;
        write_atomic(&self.catalog_path(), &serde_json::to_vec(snapshot)?)
    }

    /// Writes the new catalog, then drops the icons it no longer references. Pruning only after
    /// a successful write keeps the previous catalog's icons when the write fails.
    pub fn commit(&self, apps: Vec<CatalogApp>) -> std::io::Result<Snapshot> {
        // One lock around write and prune: another helper never prunes between the two.
        let _lock = FileLock::acquire(&self.catalog_path());
        let snapshot = Snapshot::new(apps);
        self.save(&snapshot)?;
        self.prune_icons(&snapshot.apps);
        Ok(snapshot)
    }

    pub fn icons_exist(&self, stem: &str) -> bool {
        ICON_SIZES.iter().all(|&size| self.icon_path(stem, size, IconScheme::Dark).is_file())
    }

    /// Deletes icon files no app references any more.
    pub fn prune_icons(&self, apps: &[CatalogApp]) {
        let _lock = FileLock::acquire(&self.catalog_path());
        let keep: HashSet<String> = apps
            .iter()
            .filter_map(|a| a.icon.as_deref())
            .flat_map(|stem| {
                ICON_SIZES.into_iter().flat_map(move |size| {
                    [IconScheme::Dark, IconScheme::Light].map(|scheme| icon_file(stem, size, scheme))
                })
            })
            .collect();
        let Ok(entries) = fs::read_dir(self.icons_dir()) else { return };
        for entry in entries.flatten() {
            if !keep.contains(entry.file_name().to_string_lossy().as_ref()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn icon_file(stem: &str, size: u32, scheme: IconScheme) -> String {
    format!("{stem}-{size}{}.png", scheme.suffix())
}

/// Icon file stem: id hash plus fingerprint hash, so a changed fingerprint yields a new file
/// name and no cache keyed by file name serves a stale icon.
pub fn icon_stem(app: &CatalogApp) -> String {
    // The schema version is hashed in so re-extracted icons never reuse an earlier name.
    let fingerprint = format!("{SCHEMA_VERSION}:{}", app.fingerprint);
    format!("{:08x}-{:06x}", fnv1a(&app.id) as u32, fnv1a(&fingerprint) as u32 & 0xff_ffff)
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// Outcome of comparing a fresh scan with the cached catalog.
#[derive(Debug, PartialEq)]
pub struct Reconciled {
    pub apps: Vec<CatalogApp>,
    /// Indexes into `apps` whose icons must be (re-)extracted.
    pub needs_icons: Vec<usize>,
}

/// Merges a fresh scan with the cache by `id`: an icon is reused only when the fingerprint is
/// unchanged and the files are still there; everything else is queued for extraction.
pub fn reconcile(previous: &[CatalogApp], fresh: Vec<CatalogApp>, icons_exist: impl Fn(&str) -> bool) -> Reconciled {
    let old: std::collections::HashMap<&str, &CatalogApp> = previous.iter().map(|a| (a.id.as_str(), a)).collect();
    let mut needs_icons = Vec::new();
    let apps: Vec<CatalogApp> = fresh
        .into_iter()
        .enumerate()
        .map(|(i, mut app)| {
            let reusable = old
                .get(app.id.as_str())
                .filter(|prev| prev.fingerprint == app.fingerprint)
                .and_then(|prev| prev.icon.clone())
                .filter(|stem| icons_exist(stem));
            match reusable {
                Some(stem) => app.icon = Some(stem),
                None => needs_icons.push(i),
            }
            app
        })
        .collect();
    Reconciled { apps, needs_icons }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        catalog::model::{AppKind, LinkTarget, win32_fingerprint},
        fsutil::TempDir,
    };

    fn app(exe: &str, size: u64, icon: Option<&str>) -> CatalogApp {
        let target = LinkTarget { exe: Some(exe.into()), ..Default::default() };
        let mut app = CatalogApp::new(exe.into(), AppKind::Win32, target, format!("shell:AppsFolder\\{exe}"));
        app.fingerprint = win32_fingerprint(exe, size, 1);
        app.icon = icon.map(Into::into);
        app
    }

    #[test]
    fn unchanged_apps_keep_their_icons_and_changed_ones_are_requeued() {
        let previous = vec![app("a.exe", 1, Some("ia")), app("b.exe", 1, Some("ib")), app("gone.exe", 1, Some("ig"))];
        let fresh = vec![app("a.exe", 1, None), app("b.exe", 2, None), app("new.exe", 1, None)];
        let out = reconcile(&previous, fresh, |_| true);
        assert_eq!(out.apps[0].icon.as_deref(), Some("ia"));
        assert_eq!(out.apps[1].icon, None);
        assert_eq!(out.needs_icons, [1, 2]);
        assert_eq!(out.apps.len(), 3);
    }

    #[test]
    fn missing_icon_files_force_re_extraction() {
        let previous = vec![app("a.exe", 1, Some("ia"))];
        let out = reconcile(&previous, vec![app("a.exe", 1, None)], |_| false);
        assert_eq!(out.needs_icons, [0]);
    }

    #[test]
    fn icon_stem_changes_with_fingerprint_not_with_name() {
        let a = app("a.exe", 1, None);
        let mut renamed = a.clone();
        renamed.name = "Other".into();
        assert_eq!(icon_stem(&a), icon_stem(&renamed));
        assert_ne!(icon_stem(&a), icon_stem(&app("a.exe", 2, None)));
        assert_ne!(icon_stem(&a), icon_stem(&app("b.exe", 1, None)));
    }

    #[test]
    fn cache_round_trips_and_rejects_other_schema_versions() {
        let tmp = TempDir::new("catalog-cache");
        let cache = CatalogCache::new(tmp.0.join("Zuno"));
        assert!(cache.load().apps.is_empty());
        let snapshot = Snapshot::new(vec![app("a.exe", 1, Some("ia"))]);
        cache.save(&snapshot).unwrap();
        assert_eq!(cache.load(), snapshot);

        fs::write(cache.catalog_path(), r#"{"schema":999,"apps":[]}"#).unwrap();
        assert!(cache.load().apps.is_empty());
        fs::write(cache.catalog_path(), "not json").unwrap();
        assert!(cache.load().apps.is_empty());
    }

    #[test]
    fn failed_write_keeps_every_icon() {
        let tmp = TempDir::new("catalog-commit");
        let cache = CatalogCache::new(&tmp.0);
        fs::create_dir_all(cache.icons_dir()).unwrap();
        fs::write(cache.icon_path("old", 32, IconScheme::Dark), b"png").unwrap();
        // A directory where catalog.json should go makes the write fail.
        fs::create_dir_all(cache.catalog_path()).unwrap();
        assert!(cache.commit(vec![app("a.exe", 1, Some("new"))]).is_err());
        assert!(cache.icon_path("old", 32, IconScheme::Dark).exists());
    }

    #[test]
    fn concurrent_saves_leave_a_valid_catalog_and_no_temp_files() {
        let tmp = TempDir::new("catalog-concurrent");
        let cache = CatalogCache::new(&tmp.0);
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let cache = cache.clone();
                std::thread::spawn(move || {
                    for i in 0..10 {
                        let snapshot = Snapshot::new(vec![app(&format!("{t}-{i}.exe"), 1, None)]);
                        cache.save(&snapshot).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(cache.load().apps.len(), 1);
        let files: Vec<_> = fs::read_dir(&tmp.0).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(files.len(), 2, "only catalog.json and icons/ remain: {files:?}");
    }

    #[test]
    fn prune_removes_only_unreferenced_icons() {
        let tmp = TempDir::new("catalog-prune");
        let cache = CatalogCache::new(&tmp.0);
        fs::create_dir_all(cache.icons_dir()).unwrap();
        for stem in ["keep", "drop"] {
            for size in ICON_SIZES {
                for scheme in [IconScheme::Dark, IconScheme::Light] {
                    fs::write(cache.icon_path(stem, size, scheme), b"png").unwrap();
                }
            }
        }
        assert!(cache.icons_exist("keep"));
        cache.prune_icons(&[app("a.exe", 1, Some("keep"))]);
        assert!(cache.icons_exist("keep"));
        assert!(cache.icon_path("keep", 64, IconScheme::Light).exists());
        assert!(!cache.icons_exist("drop"));
        assert!(!cache.icon_path("drop", 64, IconScheme::Light).exists());
    }
}
