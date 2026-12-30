//! What every surface reads: the config, the app catalog, the strings and the resolved themes
//! (`%APPDATA%\Zuno`, `%LOCALAPPDATA%\Zuno`).
//!
//! Writes go through [`Store::edit`] (`ConfigStore::edit`: under a cross-process lock, the edit
//! runs on the file's current content and is saved atomically). The file watcher brings outside
//! edits in (a hand edit, the catalog helper); a reload never renames or rewrites a file it cannot
//! parse, only the first load moves a corrupt one aside.

use std::path::{Path, PathBuf};

use zuno_core::{
    catalog::{CatalogApp, CatalogCache},
    config::{self, Appearance, Config, ConfigStore, Item, LoadStatus, Pinned},
    i18n::{self, Language},
    material, personalize, platform,
    recent::RecentList,
    theme::ThemeChoice,
    tokens::ResolvedTheme,
    user_themes::{ThemeStore, UserTheme},
};
use zuno_shell::gpui::{App, Global};

pub struct Store {
    config_store: ConfigStore,
    cache: CatalogCache,
    theme_store: ThemeStore,
    recent_path: PathBuf,
    system_languages: Vec<String>,
    pub config: Config,
    /// No config file existed at start: the very first run.
    pub first_run: bool,
    pub apps: Vec<CatalogApp>,
    pub recent: RecentList,
    pub user_themes: Vec<UserTheme>,
}

impl Global for Store {}

/// The resolved theme of each surface. Adaptive resolves windows from the Windows app mode and
/// the dock from the system (taskbar) mode, so the dock always grows out of the taskbar.
#[derive(Clone, Debug, PartialEq)]
pub struct Themes {
    pub window: ResolvedTheme,
    pub dock: ResolvedTheme,
    /// The desktop widgets': the window's mode, each card made of its material.
    pub widget: ResolvedTheme,
}

/// What a reload changed, so each surface only redoes what it must.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub config: bool,
    pub catalog: bool,
    pub themes: bool,
    pub recent: bool,
}

impl Store {
    pub fn load() -> Self {
        let dir = ConfigStore::default_dir().unwrap_or_else(|| std::env::temp_dir().join("Zuno"));
        let config_store = ConfigStore::new(dir);
        let cache_dir = CatalogCache::default_dir().unwrap_or_else(|| std::env::temp_dir().join("Zuno"));
        let cache = CatalogCache::new(cache_dir);
        let theme_store = ThemeStore::new(config_store.dir().join("themes"));
        let loaded = config_store.load();
        match &loaded.status {
            LoadStatus::Loaded | LoadStatus::Missing => {}
            status => eprintln!("config {}: {status:?}", config_store.path().display()),
        }
        Self {
            recent_path: cache.dir().join("recent.json"),
            first_run: loaded.status == LoadStatus::Missing,
            config: loaded.config,
            apps: cache.load().apps,
            recent: RecentList::load(&cache.dir().join("recent.json")),
            user_themes: theme_store.list(),
            system_languages: platform::user_ui_languages(),
            config_store,
            cache,
            theme_store,
        }
    }

    pub fn of(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// Folders to watch for outside changes (config, user themes, catalog cache, Recent).
    pub fn watched_dirs(&self) -> Vec<PathBuf> {
        vec![self.config_store.dir().to_path_buf(), self.cache.dir().to_path_buf()]
    }

    pub fn language(&self) -> Language {
        i18n::resolve(self.config.general.language, &self.system_languages)
    }

    pub fn themes(&self) -> Themes {
        self.themes_with(&self.config.appearance)
    }

    /// Every surface's theme with other personalization options than the saved ones.
    pub fn themes_with(&self, prefs: &Appearance) -> Themes {
        let windows_animations = platform::animations_enabled();
        let choice = ThemeChoice::parse(&prefs.theme, &self.user_themes);
        let animations = personalize::animations_on(prefs.motion, windows_animations);
        let surface = |dark: bool, percent: u32, card: bool| {
            let mut palette = personalize::apply(&choice.resolve(dark, &self.user_themes), prefs, windows_animations);
            if card {
                material::sheet(&mut palette, personalize::background_moves(prefs, windows_animations));
            }
            let mut resolved = ResolvedTheme::new(&palette, prefs, animations);
            let offered = zuno_core::config::UI_SCALES.contains(&percent);
            resolved.ui_scale = if offered { percent as f32 / 100.0 } else { 1.0 };
            resolved
        };
        Themes {
            window: self.window_theme(prefs.clone()),
            dock: surface(platform::uses_dark_mode(false), prefs.dock_scale, false),
            widget: surface(platform::uses_dark_mode(true), prefs.widget_scale, true),
        }
    }

    /// The hub's theme with other personalization options than the saved ones (a slider being
    /// dragged, a material on offer).
    pub fn window_theme(&self, mut prefs: Appearance) -> ResolvedTheme {
        // The moving background belongs only to the dock and desktop widgets.
        prefs.background_motion = false;
        let dark = platform::uses_dark_mode(true);
        let palette = ThemeChoice::parse(&prefs.theme, &self.user_themes).resolve(dark, &self.user_themes);
        ResolvedTheme::resolve(&palette, &prefs, platform::animations_enabled())
    }

    pub fn theme_store(&self) -> &ThemeStore {
        &self.theme_store
    }

    /// Reads the user themes again after saving or deleting one.
    pub fn reload_user_themes(&mut self) {
        self.user_themes = self.theme_store.list();
    }

    /// The folder of the config file (`%APPDATA%\Zuno`).
    #[cfg_attr(not(feature = "game-reminders"), allow(dead_code))]
    pub fn data_dir(&self) -> &std::path::Path {
        self.config_store.dir()
    }

    pub fn cache(&self) -> &CatalogCache {
        &self.cache
    }

    /// Re-reads every file.
    pub fn reload(&mut self) -> Changes {
        let mut changes = Changes::default();
        if let Some(config) = read_config(&self.config_store)
            && config != self.config
        {
            changes.themes |= config.appearance != self.config.appearance;
            self.config = config;
            changes.config = true;
        }
        let apps = self.cache.load().apps;
        if apps != self.apps {
            self.apps = apps;
            changes.catalog = true;
        }
        let recent = RecentList::load(&self.recent_path);
        if recent != self.recent {
            self.recent = recent;
            changes.recent = true;
        }
        let user_themes = self.theme_store.list();
        if user_themes != self.user_themes {
            self.user_themes = user_themes;
            changes.themes = true;
        }
        changes
    }

    /// Edits the config: on the file's current content, saved at once (see the module notes).
    /// Returns `f`'s result and what changed in memory; the caller tells the surfaces.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Config) -> R) -> (R, Changes) {
        let before = self.config.clone();
        let (result, saved) = self.config_store.edit(&mut self.config, f);
        if let Err(e) = saved {
            eprintln!("config {} not saved: {e}", self.config_store.path().display());
        }
        let changes = Changes {
            config: self.config != before,
            themes: self.config.appearance != before.appearance,
            ..Changes::default()
        };
        (result, changes)
    }

    /// Records a launch in Recent (the file is read again first, so no other writer's entry is lost).
    pub fn record_launch(&mut self, item: &Item) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        match RecentList::record_in(&self.recent_path, item, now) {
            Ok(list) => self.recent = list,
            Err(e) => eprintln!("recent save failed: {e}"),
        }
    }

    /// Resolves an item by id: pinned, inside any set, in Recent, then straight from the catalog.
    pub fn find_item(&self, id: &str) -> Option<Item> {
        let pinned = self.config.pinned.iter().filter_map(|p| match p {
            Pinned::Item(item) => Some(item),
            Pinned::Set { .. } => None,
        });
        let in_sets = self.config.sets.iter().flat_map(|s| s.items.iter());
        let recent = self.recent.entries().iter().map(|r| &r.item);
        pinned
            .chain(in_sets)
            .chain(recent)
            .find(|item| item.id == id)
            .cloned()
            .or_else(|| self.apps.iter().find(|a| a.id == id).map(Item::from_app))
    }

    /// Where Recent lives, for launches recorded off the UI thread ([`record_recent`]).
    pub fn recent_path(&self) -> PathBuf {
        self.recent_path.clone()
    }
}

/// Adds a launch to Recent from any thread. The file is read again first, so no other writer's
/// entry is lost; the file watcher brings the change into the [`Store`].
pub fn record_recent(path: &Path, item: &Item) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Err(e) = RecentList::record_in(path, item, now) {
        eprintln!("recent save failed: {e}");
    }
}

/// The config on disk; `None` when it is missing or unreadable (never renamed).
fn read_config(store: &ConfigStore) -> Option<Config> {
    let text = std::fs::read_to_string(store.path()).ok()?;
    match config::parse(&text) {
        Ok(config) => Some(config),
        Err(e) => {
            eprintln!("config {} not read: {e:?}", store.path().display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zuno_core::config::{MaterialPref, MotionPref};

    #[test]
    fn only_the_dock_and_desktop_widgets_use_background_motion() {
        let store = Store {
            config_store: ConfigStore::new(PathBuf::new()),
            cache: CatalogCache::new(PathBuf::new()),
            theme_store: ThemeStore::new(PathBuf::new()),
            recent_path: PathBuf::new(),
            system_languages: vec![],
            config: Config::default(),
            first_run: false,
            apps: vec![],
            recent: RecentList::default(),
            user_themes: vec![],
        };
        for material in [MaterialPref::Solid, MaterialPref::Mica, MaterialPref::Aurora] {
            let prefs =
                Appearance { material, motion: MotionPref::Full, background_motion: true, ..Default::default() };
            let themes = store.themes_with(&prefs);
            let still = store.themes_with(&Appearance { background_motion: false, ..prefs });
            assert_eq!(themes.window, still.window);
            assert_eq!(themes.window.recipe.is_none(), material == MaterialPref::Solid);
            assert!(themes.window.recipe.is_none_or(|r| !r.moving && r.drift.iter().all(|light| light.a == 0)));
            assert!(themes.dock.recipe.is_some_and(|r| r.moving));
            assert!(themes.widget.recipe.is_some_and(|r| r.moving));
        }
    }
}
