//! Localization shared by the Rust side (tray) and the UI, which receives the resolved messages.
//! Dictionaries live in `resources/locales` as flat `key → text` JSON; English is the fallback.

#[cfg(any(not(debug_assertions), test))]
use std::sync::OnceLock;
use std::{borrow::Cow, collections::BTreeMap, fmt::Display};

use serde::{Deserialize, Serialize};

const EN: &str = include_str!("../../../resources/locales/en.json");
const ES: &str = include_str!("../../../resources/locales/es.json");
// The GitHub and Service status widgets keep their strings apart (merged over the main ones).
const NET_EN: &str = include_str!("../../../resources/locales/net.en.json");
const NET_ES: &str = include_str!("../../../resources/locales/net.es.json");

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

    fn sources(self) -> [(&'static str, &'static str); 2] {
        match self {
            Self::En => [("en.json", EN), ("net.en.json", NET_EN)],
            Self::Es => [("es.json", ES), ("net.es.json", NET_ES)],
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

#[cfg(any(not(debug_assertions), test))]
fn dictionary(lang: Language) -> &'static Dictionary {
    static CACHE: [OnceLock<Dictionary>; 2] = [OnceLock::new(), OnceLock::new()];
    let slot = &CACHE[lang as usize];
    slot.get_or_init(|| {
        let mut entries = Dictionary::new();
        for (_, source) in lang.sources() {
            let part: Dictionary = serde_json::from_str(source).expect("bundled dictionary is valid JSON");
            entries.extend(part);
        }
        entries
    })
}

#[cfg(debug_assertions)]
fn load_dictionary_from(lang: Language, dev_dir: Option<&std::path::Path>) -> Dictionary {
    let mut entries = Dictionary::new();
    for (file_name, embedded) in lang.sources() {
        let disk_part = dev_dir.and_then(|dir| {
            let path = dir.join("locales").join(file_name);
            match std::fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<Dictionary>(&text) {
                    Ok(part) => Some(part),
                    Err(e) => {
                        eprintln!("dev locale {} invalid, using bundled: {e}", path.display());
                        None
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => {
                    eprintln!("dev locale {} unreadable, using bundled: {e}", path.display());
                    None
                }
            }
        });
        let part =
            disk_part.unwrap_or_else(|| serde_json::from_str(embedded).expect("bundled dictionary is valid JSON"));
        entries.extend(part);
    }
    entries
}

#[cfg(debug_assertions)]
fn load_messages_from(language: Language, dev_dir: Option<&std::path::Path>) -> Messages {
    let en = load_dictionary_from(Language::En, dev_dir);
    let entries = if language == Language::En { en } else { merge(&en, &load_dictionary_from(language, dev_dir)) };
    Messages { language, entries }
}

/// Messages for one language with English filled in for missing keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Messages {
    pub language: Language,
    pub entries: Dictionary,
}

impl Messages {
    pub fn new(language: Language) -> Self {
        #[cfg(debug_assertions)]
        {
            load_messages_from(language, crate::dev_resources_dir().as_deref())
        }
        #[cfg(not(debug_assertions))]
        {
            Self { language, entries: merge(dictionary(Language::En), dictionary(language)) }
        }
    }

    /// Text for `key`, or the key itself so a missing string is visible instead of blank.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.entries.get(key).map_or(key, String::as_str)
    }

    /// Same lookup as [`get`](Self::get), under the name the UI call sites use (`t(key)` in
    /// `app/src/lib/i18n.svelte.ts`).
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.get(key)
    }

    /// [`t`](Self::t) with `{name}` placeholders replaced by `params`. Like the TypeScript
    /// version, a placeholder without a matching parameter stays as written and the key itself is
    /// the text when missing, so gaps are visible.
    pub fn t_with<'a>(&'a self, key: &'a str, params: &[(&str, &dyn Display)]) -> Cow<'a, str> {
        interpolate(self.get(key), params)
    }

    /// Text for a count: `<key>.one` when `count` is 1 and it exists, else `<key>.other`, else
    /// `<key>`, always with `{count}` filled in plus `params`. This is the rule the Svelte
    /// call sites apply by hand (`count === 1 ? t('x.one') : t('x', { count })`).
    pub fn plural(&self, key: &str, count: u64, params: &[(&str, &dyn Display)]) -> String {
        let one = format!("{key}.one");
        let other = format!("{key}.other");
        let has = |k: &str| self.entries.contains_key(k);
        let chosen = if count == 1 && has(&one) {
            one.as_str()
        } else if has(&other) {
            other.as_str()
        } else {
            key
        };
        let mut all: Vec<(&str, &dyn Display)> = vec![("count", &count)];
        all.extend_from_slice(params);
        interpolate(self.get(chosen), &all).into_owned()
    }
}

/// Replaces `{word}` (ASCII letters, digits, `_`) with the parameter of that name.
fn interpolate<'a>(text: &'a str, params: &[(&str, &dyn Display)]) -> Cow<'a, str> {
    if params.is_empty() || !text.contains('{') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('}');
        let name = end
            .map(|e| &after[..e])
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        match (name, end) {
            (Some(name), Some(end)) => {
                match params.iter().find(|(k, _)| *k == name) {
                    Some((_, value)) => out.push_str(&value.to_string()),
                    None => out.push_str(&rest[start..start + end + 2]),
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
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

    #[test]
    fn interpolates_like_the_typescript_helper() {
        let m = Messages::new(Language::En);
        let owned = |k: &str, p: &[(&str, &dyn Display)]| m.t_with(k, p).into_owned();
        assert_eq!(owned("search.empty", &[("query", &"xyz")]), "No results for “xyz”");
        assert_eq!(owned("dock.section.position", &[("index", &2), ("count", &5)]), "2 of 5 · scroll to switch");
        // A missing parameter keeps its placeholder; extra parameters are ignored.
        assert_eq!(owned("dock.section.position", &[("index", &2)]), "2 of {count} · scroll to switch");
        assert_eq!(owned("tray.quit", &[("unused", &1)]), m.t("tray.quit"));
        assert_eq!(owned("no.such.key", &[("a", &1)]), "no.such.key");
        assert_eq!(interpolate("{a} {b}{a}", &[("a", &"x")]), "x {b}x");
        for odd in ["{", "}", "{}", "{ a}", "a{b", "{{a}}"] {
            assert_eq!(interpolate(odd, &[("a", &"x")]), odd.replace("{a}", "x"), "{odd}");
        }
    }

    #[test]
    fn plural_picks_one_other_or_the_base_key() {
        let en = Messages::new(Language::En);
        let es = Messages::new(Language::Es);
        assert_eq!(en.plural("dock.card.windows", 1, &[]), "1 window");
        assert_eq!(en.plural("dock.card.windows", 3, &[]), "3 windows");
        assert_eq!(es.plural("dock.card.windows", 3, &[]), "3 ventanas");
        // `set.items` and `section.items` have `.one` and a base text instead of `.other`.
        assert_eq!(en.plural("set.items", 1, &[]), "1 item");
        assert_eq!(en.plural("set.items", 0, &[]), "0 items");
        assert_eq!(es.plural("set.items", 7, &[]), "7 elementos");
        assert_eq!(en.plural("section.items", 1, &[]), "1 item");
        assert_eq!(en.plural("section.items", 2, &[]), "2 items");
        assert_eq!(es.plural("section.items", 1, &[]), "1 elemento");
        assert_eq!(es.plural("section.items", 2, &[]), "2 elementos");
        assert_eq!(en.plural("set.layout.saved", 2, &[]), "layout saved for 2 monitors");
        // A key with neither form is shown as is.
        assert_eq!(en.plural("no.such.key", 2, &[]), "no.such.key");
    }

    fn placeholders(text: &str) -> Vec<&str> {
        let mut names: Vec<&str> = text.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n)).collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn translations_use_the_same_placeholders_as_english() {
        let (en, es) = (dictionary(Language::En), dictionary(Language::Es));
        for (key, text) in en {
            assert_eq!(placeholders(text), placeholders(&es[key]), "{key}");
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn dev_disk_override_loads_base_and_split_files_with_safe_fallback() {
        let dir = std::env::temp_dir().join(format!("zuno-dev-locale-test-{}", std::process::id()));
        let locales_dir = dir.join("locales");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&locales_dir).unwrap();

        // Missing files fall back to bundled dictionaries.
        let bundled = load_messages_from(Language::Es, Some(&dir));
        assert_eq!(bundled.get("tray.quit"), "Salir");

        // Valid overrides on both main and split (`net.*`) files apply live.
        std::fs::write(locales_dir.join("en.json"), r#"{"tray.quit": "Exit Live", "only.en": "Fallback EN"}"#).unwrap();
        std::fs::write(locales_dir.join("net.en.json"), r#"{"widgets.kind.github": "GH Live"}"#).unwrap();
        std::fs::write(locales_dir.join("es.json"), r#"{"tray.quit": "Salir Live"}"#).unwrap();

        let en = load_messages_from(Language::En, Some(&dir));
        assert_eq!(en.get("tray.quit"), "Exit Live");
        assert_eq!(en.get("widgets.kind.github"), "GH Live");

        let es = load_messages_from(Language::Es, Some(&dir));
        assert_eq!(es.get("tray.quit"), "Salir Live");
        assert_eq!(es.get("only.en"), "Fallback EN");

        // Malformed JSON falls back per-file to the embedded dictionary without breaking valid siblings.
        std::fs::write(locales_dir.join("en.json"), "{ broken").unwrap();
        let recovered = load_messages_from(Language::En, Some(&dir));
        assert_eq!(recovered.get("tray.quit"), dictionary(Language::En)["tray.quit"]);
        assert_eq!(recovered.get("widgets.kind.github"), "GH Live");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
