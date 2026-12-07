//! Localization shared by the Rust side (tray) and the UI, which receives the resolved messages.
//! Dictionaries live in `resources/locales` as flat `key → text` JSON; English is the fallback.

use std::{collections::BTreeMap, sync::OnceLock};

use serde::{Deserialize, Serialize};

const EN: &str = include_str!("../../../resources/locales/en.json");
const ES: &str = include_str!("../../../resources/locales/es.json");

/// User choice stored in the config.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguagePref {
    /// Follow the Windows display language.
    #[default]
    System,
    En,
    Es,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Es,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::En, Language::Es];

    pub fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    /// Matches a BCP 47 tag such as `es-MX` on its primary subtag.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_']).next()?;
        Self::ALL.into_iter().find(|l| l.tag().eq_ignore_ascii_case(primary))
    }

    fn source(self) -> &'static str {
        match self {
            Self::En => EN,
            Self::Es => ES,
        }
    }
}

/// Explicit preference wins; otherwise the first supported Windows UI language; otherwise English.
pub fn resolve(pref: LanguagePref, system_tags: &[String]) -> Language {
    match pref {
        LanguagePref::En => Language::En,
        LanguagePref::Es => Language::Es,
        LanguagePref::System => system_tags.iter().find_map(|t| Language::from_tag(t)).unwrap_or(Language::En),
    }
}

type Dictionary = BTreeMap<String, String>;

fn dictionary(lang: Language) -> &'static Dictionary {
    static CACHE: [OnceLock<Dictionary>; 2] = [OnceLock::new(), OnceLock::new()];
    let slot = &CACHE[lang as usize];
    slot.get_or_init(|| serde_json::from_str(lang.source()).expect("bundled dictionary is valid JSON"))
}

/// Messages for one language with English filled in for missing keys.
#[derive(Clone, Debug, Serialize)]
pub struct Messages {
    pub language: Language,
    pub entries: Dictionary,
}

impl Messages {
    pub fn new(language: Language) -> Self {
        Self { language, entries: merge(dictionary(Language::En), dictionary(language)) }
    }

    /// Text for `key`, or the key itself so a missing string is visible instead of blank.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.entries.get(key).map_or(key, String::as_str)
    }
}

fn merge(fallback: &Dictionary, overlay: &Dictionary) -> Dictionary {
    let mut entries = fallback.clone();
    entries.extend(overlay.iter().map(|(k, v)| (k.clone(), v.clone())));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dictionary_has_exactly_the_english_keys() {
        let en: Vec<_> = dictionary(Language::En).keys().collect();
        for lang in Language::ALL {
            let keys: Vec<_> = dictionary(lang).keys().collect();
            assert_eq!(keys, en, "{lang:?} keys differ from en");
            assert!(dictionary(lang).values().all(|v| !v.trim().is_empty()), "{lang:?} has empty text");
        }
    }

    #[test]
    fn resolves_preference_then_system_then_english() {
        let tags = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(resolve(LanguagePref::System, &tags(&["es-MX", "en-US"])), Language::Es);
        assert_eq!(resolve(LanguagePref::System, &tags(&["fr-FR", "en-GB"])), Language::En);
        assert_eq!(resolve(LanguagePref::System, &tags(&["de-DE"])), Language::En);
        assert_eq!(resolve(LanguagePref::System, &[]), Language::En);
        assert_eq!(resolve(LanguagePref::En, &tags(&["es-ES"])), Language::En);
        assert_eq!(resolve(LanguagePref::Es, &[]), Language::Es);
    }

    #[test]
    fn lookup_falls_back_to_english_then_key() {
        assert_eq!(Messages::new(Language::Es).get("tray.quit"), "Salir");
        let dict = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let entries = merge(&dict(&[("a", "A"), ("b", "B")]), &dict(&[("a", "Á")]));
        let partial = Messages { language: Language::Es, entries };
        assert_eq!(partial.get("a"), "Á");
        assert_eq!(partial.get("b"), "B");
        assert_eq!(partial.get("missing.key"), "missing.key");
    }
}
