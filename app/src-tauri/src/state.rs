//! Process-wide app state: the loaded config, the resolved locale, the active theme, the cached
//! app catalog and the recent-launch history.

use std::{
    path::PathBuf,
    sync::{
        Mutex, MutexGuard, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use zuno_core::{
    catalog::{CatalogApp, CatalogCache},
    config::{Appearance, Config, ConfigError, ConfigStore, Item, LoadStatus},
    dock::media::MediaInfo,
    i18n::{self, LanguagePref, Messages},
    personalize, platform,
    recent::RecentList,
    theme::{Theme, ThemeChoice},
    user_themes::{ThemeStore, UserTheme},
};

pub struct AppState {
    store: ConfigStore,
    can_save: bool,
    first_run: bool,
    system_languages: Vec<String>,
    themes: RwLock<Themes>,
    /// User-made themes, read from [`Self::theme_store`] at start and after every change.
    user_themes: RwLock<Vec<UserTheme>>,
    pub theme_store: ThemeStore,
    pub cache: CatalogCache,
    recent_path: PathBuf,
    inner: Mutex<Inner>,
    reconcile: Mutex<ReconcileFlags>,
    runtime: Mutex<crate::sets::Runtime>,
    /// The hub window is shown: widgets and Running sets push live updates only then.
    hub_visible: AtomicBool,
    /// Latest media session, for the hub's Media widget (the dock keeps its own copy).
    media: Mutex<Option<MediaInfo>>,
}

pub struct Inner {
    pub config: Config,
    pub messages: Messages,
    pub apps: Vec<CatalogApp>,
    pub recent: RecentList,
    last_reconcile: Instant,
}

/// The resolved theme of each surface, personalized. Adaptive resolves windows from the Windows
/// app mode and the dock from the system (taskbar) mode, so the dock always grows out of the
/// taskbar.
#[derive(Clone, PartialEq)]
pub struct Themes {
    pub window: Theme,
    pub dock: Theme,
    /// The personalization options the pages apply besides tokens (layout, icons).
    pub prefs: Appearance,
    /// Anything animates (the motion option, or Windows' "Animation effects").
    pub animations: bool,
}

impl Themes {
    fn resolve(prefs: &Appearance, users: &[UserTheme]) -> Self {
        let choice = ThemeChoice::parse(&prefs.theme, users);
        let animations = personalize::animations_on(prefs.motion, platform::animations_enabled());
        let palette =
            |dark: bool| personalize::apply(&choice.resolve(dark, users), prefs, platform::animations_enabled());
        Self {
            window: palette(platform::uses_dark_mode(true)),
            dock: palette(platform::uses_dark_mode(false)),
            prefs: prefs.clone(),
            animations,
        }
    }
}

/// Locale as sent to the UI: resolved language, the user's preference and all messages.
#[derive(Clone, Serialize)]
pub struct LocalePayload {
    pub language: &'static str,
    pub pref: LanguagePref,
    pub entries: std::collections::BTreeMap<String, String>,
}

#[derive(Default)]
struct ReconcileFlags {
    running: bool,
    /// A change arrived while the helper was running: go again once it finishes.
    rerun: bool,
}

impl AppState {
    pub fn load() -> Self {
        let dir = ConfigStore::default_dir().unwrap_or_else(|| std::env::temp_dir().join("Zuno"));
        let store = ConfigStore::new(dir);
        let loaded = store.load();
        match &loaded.status {
            LoadStatus::Loaded | LoadStatus::Missing => {}
            status => eprintln!("config {}: {status:?}", store.path().display()),
        }
        let system_languages = platform::user_ui_languages();
        let config = loaded.config;
        let messages = Messages::new(i18n::resolve(config.general.language, &system_languages));
        let cache_dir = CatalogCache::default_dir().unwrap_or_else(|| std::env::temp_dir().join("Zuno"));
        let cache = CatalogCache::new(cache_dir);
        let recent_path = cache.dir().join("recent.json");
        // The cached catalog is read synchronously (a few ms) so the first paint already has apps.
        let apps = cache.load().apps;
        let theme_store = ThemeStore::new(store.dir().join("themes"));
        let user_themes = theme_store.list();
        Self {
            themes: RwLock::new(Themes::resolve(&config.appearance, &user_themes)),
            user_themes: RwLock::new(user_themes),
            theme_store,
            can_save: loaded.status.allows_save(),
            first_run: loaded.status == LoadStatus::Missing,
            store,
            system_languages,
            recent_path: recent_path.clone(),
            cache,
            inner: Mutex::new(Inner {
                config,
                messages,
                apps,
                recent: RecentList::load(&recent_path),
                last_reconcile: Instant::now(),
            }),
            reconcile: Mutex::new(ReconcileFlags::default()),
            runtime: Mutex::new(crate::sets::Runtime::default()),
            hub_visible: AtomicBool::new(false),
            media: Mutex::new(None),
        }
    }

    pub fn themes(&self) -> Themes {
        self.themes.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Theme of the hub window (motion tokens are shared by every theme).
    pub fn window_theme(&self) -> Theme {
        self.themes().window
    }

    pub fn dock_theme(&self) -> Theme {
        self.themes().dock
    }

    /// Anything animates: the motion option, or Windows' "Animation effects" when it follows them.
    pub fn animations(&self) -> bool {
        self.themes.read().unwrap_or_else(|e| e.into_inner()).animations
    }

    pub fn user_themes(&self) -> Vec<UserTheme> {
        self.user_themes.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Reads the themes folder again (after a theme was saved, imported or deleted).
    pub fn reload_user_themes(&self) {
        let list = self.theme_store.list();
        *self.user_themes.write().unwrap_or_else(|e| e.into_inner()) = list;
    }

    /// Re-resolves the configured theme and personalization (after a change in Settings, of the
    /// Windows mode or of the Windows animation setting).
    pub fn reload_theme(&self) -> (Themes, Themes) {
        let prefs = self.lock().config.appearance.clone();
        let next = Themes::resolve(&prefs, &self.user_themes());
        let mut themes = self.themes.write().unwrap_or_else(|e| e.into_inner());
        let previous = std::mem::replace(&mut *themes, next.clone());
        (previous, next)
    }

    pub fn is_first_run(&self) -> bool {
        self.first_run
    }

    pub fn text(&self, key: &str) -> String {
        self.lock().messages.get(key).to_string()
    }

    pub fn locale(&self) -> LocalePayload {
        let inner = self.lock();
        LocalePayload {
            language: inner.messages.language.tag(),
            pref: inner.config.general.language,
            entries: inner.messages.entries.clone(),
        }
    }

    /// Stores the preference and re-resolves the language. Returns the new locale.
    pub fn set_language(&self, pref: LanguagePref) -> Result<LocalePayload, ConfigError> {
        if self.can_save {
            let mut inner = self.lock();
            let (_, saved) = self.store.edit(&mut inner.config, |c| c.general.language = pref);
            saved?;
        } else {
            self.lock().config.general.language = pref;
        }
        self.lock().messages = Messages::new(i18n::resolve(pref, &self.system_languages));
        Ok(self.locale())
    }

    /// Replaces the whole config (import, reset), re-resolves the language and persists it.
    pub fn replace_config(&self, config: Config) {
        let mut inner = self.lock();
        inner.messages = Messages::new(i18n::resolve(config.general.language, &self.system_languages));
        inner.config = config;
        if self.can_save
            && let Err(e) = self.store.save(&inner.config)
        {
            eprintln!("config save failed: {e}");
        }
    }

    /// Logical width of a main window the user never resized: the widgets state decides and the
    /// interface size scales it.
    pub fn default_main_width(&self) -> f64 {
        let inner = self.lock();
        inner.config.hub.widgets.default_window_width() * inner.config.appearance.zoom()
    }

    /// Page zoom factor of every Zuno surface (Settings › Personalization › Interface size).
    pub fn zoom(&self) -> f64 {
        self.lock().config.appearance.zoom()
    }

    pub fn hub_visible(&self) -> bool {
        self.hub_visible.load(Ordering::Relaxed)
    }

    pub fn set_hub_visible(&self, visible: bool) {
        self.hub_visible.store(visible, Ordering::Relaxed);
    }

    pub fn media(&self) -> Option<MediaInfo> {
        self.media.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Returns true when the session changed.
    pub fn set_media(&self, info: Option<MediaInfo>) -> bool {
        let mut media = self.media.lock().unwrap_or_else(|e| e.into_inner());
        let changed = *media != info;
        *media = info;
        changed
    }

    /// An app catalog scan is running.
    pub fn reconciling(&self) -> bool {
        self.reconcile.lock().unwrap_or_else(|e| e.into_inner()).running
    }

    /// Unix seconds of the last finished catalog scan (or of start-up).
    pub fn last_reconcile_unix(&self) -> u64 {
        let age = self.lock().last_reconcile.elapsed();
        std::time::SystemTime::now()
            .checked_sub(age)
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs())
    }

    /// Runs `edit` on the config and persists the result. A config written by a newer Zuno is
    /// never overwritten, so edits then only live until exit.
    ///
    /// The GPUI build may edit the same file meanwhile (until phase 8): the edit runs on the file's
    /// current content (`ConfigStore::edit`), so neither app drops the other's changes.
    pub fn edit_config<R>(&self, edit: impl FnOnce(&mut Config) -> R) -> R {
        let mut inner = self.lock();
        if !self.can_save {
            return edit(&mut inner.config);
        }
        let (result, saved) = self.store.edit(&mut inner.config, edit);
        if let Err(e) = saved {
            eprintln!("config save failed: {e}");
        }
        result
    }

    /// Re-reads the config file (another Zuno process may have changed it). Returns true when
    /// it changed; the language follows.
    pub fn refresh_config(&self) -> bool {
        let Ok(text) = std::fs::read_to_string(self.store.path()) else { return false };
        let Ok(config) = zuno_core::config::parse(&text) else { return false };
        let mut inner = self.lock();
        if inner.config == config {
            return false;
        }
        if inner.config.general.language != config.general.language {
            inner.messages = Messages::new(i18n::resolve(config.general.language, &self.system_languages));
        }
        inner.config = config;
        true
    }

    /// Resolves an item by id: pinned, inside any set, in Recent, then straight from the catalog.
    pub fn find_item(&self, id: &str) -> Option<Item> {
        let inner = self.lock();
        let pinned = inner.config.pinned.iter().filter_map(|p| match p {
            zuno_core::config::Pinned::Item(item) => Some(item),
            zuno_core::config::Pinned::Set { .. } => None,
        });
        let in_sets = inner.config.sets.iter().flat_map(|s| s.items.iter());
        let recent = inner.recent.entries().iter().map(|r| &r.item);
        pinned
            .chain(in_sets)
            .chain(recent)
            .find(|item| item.id == id)
            .cloned()
            .or_else(|| inner.apps.iter().find(|a| a.id == id).map(Item::from_app))
    }

    pub fn record_recent(&self, item: &Item) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut inner = self.lock();
        match RecentList::record_in(&self.recent_path, item, now) {
            Ok(list) => inner.recent = list,
            Err(e) => {
                inner.recent.record(item, now);
                eprintln!("recent save failed: {e}");
            }
        }
    }

    /// Replaces the in-memory catalog with what the helper wrote to the cache.
    pub fn reload_catalog(&self) {
        let apps = self.cache.load().apps;
        let mut inner = self.lock();
        inner.apps = apps;
        inner.last_reconcile = Instant::now();
    }

    pub fn reconcile_is_older_than(&self, age: Duration) -> bool {
        self.lock().last_reconcile.elapsed() > age
    }

    /// Claims the reconcile slot. False means one is already running; it will go again.
    pub fn begin_reconcile(&self) -> bool {
        let mut flags = self.reconcile.lock().unwrap_or_else(|e| e.into_inner());
        if flags.running {
            flags.rerun = true;
            false
        } else {
            flags.running = true;
            true
        }
    }

    /// Releases the slot. True when another change arrived meanwhile and the caller should loop.
    pub fn finish_reconcile(&self) -> bool {
        let mut flags = self.reconcile.lock().unwrap_or_else(|e| e.into_inner());
        if flags.rerun {
            flags.rerun = false;
            true
        } else {
            flags.running = false;
            false
        }
    }

    /// Set launch state. Never taken while holding [`Self::lock`]'s guard or the reverse.
    pub fn runtime(&self) -> MutexGuard<'_, crate::sets::Runtime> {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic while holding the lock cannot leave the config half-written in memory.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}
