//! Process-wide app state: the loaded config, the resolved locale and the active theme.

use std::sync::Mutex;

use serde::Serialize;
use zuno_core::{
    config::{Config, ConfigError, ConfigStore, LoadStatus},
    i18n::{self, LanguagePref, Messages},
    platform,
    theme::Theme,
};

pub struct AppState {
    store: ConfigStore,
    can_save: bool,
    system_languages: Vec<String>,
    pub theme: Theme,
    inner: Mutex<Inner>,
}

struct Inner {
    config: Config,
    messages: Messages,
}

/// Locale as sent to the UI: resolved language, the user's preference and all messages.
#[derive(Clone, Serialize)]
pub struct LocalePayload {
    pub language: &'static str,
    pub pref: LanguagePref,
    pub entries: std::collections::BTreeMap<String, String>,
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
        Self {
            theme: Theme::resolve(&config.appearance.theme),
            can_save: loaded.status.allows_save(),
            store,
            system_languages,
            inner: Mutex::new(Inner { config, messages }),
        }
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
        {
            let mut inner = self.lock();
            inner.config.general.language = pref;
            inner.messages = Messages::new(i18n::resolve(pref, &self.system_languages));
            if self.can_save {
                self.store.save(&inner.config)?;
            }
        }
        Ok(self.locale())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic while holding the lock cannot leave the config half-written in memory.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}
