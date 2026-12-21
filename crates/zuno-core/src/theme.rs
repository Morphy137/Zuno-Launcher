//! Theme tokens. The UI reads only these (as CSS custom properties); Rust reads the materials.
//! Built-in themes live in `resources/themes` as JSON so user themes can share the format later.
//!
//! The configured theme is a [`ThemeChoice`]: one built-in palette, or Adaptive, which follows the
//! Windows light/dark mode with Frost (light) and Graphite (dark).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::user_themes::UserTheme;

pub const DEFAULT_THEME_ID: &str = "frost";
/// Follows the Windows mode: Frost when light, Graphite when dark.
pub const ADAPTIVE_ID: &str = "adaptive";
/// The v0.1 prototype theme, replaced by Frost (config v6 migrates it).
pub const LEGACY_THEME_ID: &str = "fluent-light";

/// Selectable themes, in the order Settings shows them.
pub const CHOICES: [&str; 9] =
    [DEFAULT_THEME_ID, "graphite", "midnight", ADAPTIVE_ID, "aurora", "ember", "forest", "sand", "rose"];

const FROST: &str = include_str!("../../../resources/themes/frost.json");
const GRAPHITE: &str = include_str!("../../../resources/themes/graphite.json");
const MIDNIGHT: &str = include_str!("../../../resources/themes/midnight.json");
const AURORA: &str = include_str!("../../../resources/themes/aurora.json");
const EMBER: &str = include_str!("../../../resources/themes/ember.json");
const FOREST: &str = include_str!("../../../resources/themes/forest.json");
const SAND: &str = include_str!("../../../resources/themes/sand.json");
const ROSE: &str = include_str!("../../../resources/themes/rose.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Material {
    /// DWM Mica backdrop: rectangular windows only (DWM ignores window regions).
    Mica,
    /// DWM Mica Alt (tabbed) backdrop: a stronger desktop tint than Mica.
    MicaAlt,
    /// DWM Acrylic (transient window) backdrop: a blurred view of what is behind the window.
    Acrylic,
    /// Opaque theme surface drawn by the page.
    Solid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Materials {
    pub window: Material,
    pub dock: Material,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    pub id: String,
    /// `light` or `dark`; drives CSS `color-scheme` and the DWM dark mode.
    pub scheme: String,
    pub material: Materials,
    /// `color` or `mono` app icons.
    pub icon_mode: String,
    pub font: BTreeMap<String, String>,
    pub radius: BTreeMap<String, String>,
    pub color: BTreeMap<String, String>,
    /// Layered CSS `box-shadow` values (depth: lift, top highlight, glow).
    #[serde(default)]
    pub shadow: BTreeMap<String, String>,
    /// Durations and easings; animations run only on interaction (idle stays at zero CPU).
    #[serde(default)]
    pub motion: BTreeMap<String, String>,
}

/// The theme a user picked, before it is resolved against the Windows mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    Fixed(&'static str),
    Adaptive,
    /// A user-made theme (see [`crate::user_themes`]).
    User(String),
}

impl ThemeChoice {
    /// The configured id; unknown, deleted and retired ids fall back to the default theme.
    pub fn parse(id: &str, users: &[UserTheme]) -> Self {
        match id {
            ADAPTIVE_ID => Self::Adaptive,
            _ if users.iter().any(|u| u.id == id) => Self::User(id.to_string()),
            _ => {
                Self::Fixed(CHOICES.iter().copied().find(|c| *c == id && *c != ADAPTIVE_ID).unwrap_or(DEFAULT_THEME_ID))
            }
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Fixed(id) => id,
            Self::Adaptive => ADAPTIVE_ID,
            Self::User(id) => id,
        }
    }

    /// The palette to use when Windows is in dark (`true`) or light mode.
    pub fn resolve(&self, dark: bool, users: &[UserTheme]) -> Theme {
        match self {
            Self::Fixed(id) => Theme::resolve(id),
            Self::Adaptive => Theme::resolve(if dark { "graphite" } else { DEFAULT_THEME_ID }),
            Self::User(id) => {
                users.iter().find(|u| &u.id == id).map_or_else(|| Theme::resolve(DEFAULT_THEME_ID), |u| u.theme())
            }
        }
    }

    /// The built-in palette this choice is drawn from (for a user theme, its base).
    pub fn base(&self, dark: bool, users: &[UserTheme]) -> String {
        match self {
            Self::User(id) => {
                users.iter().find(|u| &u.id == id).map_or(DEFAULT_THEME_ID.to_string(), |u| u.base.clone())
            }
            other => other.resolve(dark, users).id,
        }
    }

    /// Adaptive is the only choice that changes with the Windows mode.
    pub fn follows_system(&self) -> bool {
        *self == Self::Adaptive
    }
}

impl Theme {
    pub fn builtin(id: &str) -> Option<Self> {
        let embedded = match id {
            DEFAULT_THEME_ID => FROST,
            "graphite" => GRAPHITE,
            "midnight" => MIDNIGHT,
            "aurora" => AURORA,
            "ember" => EMBER,
            "forest" => FOREST,
            "sand" => SAND,
            "rose" => ROSE,
            _ => return None,
        };
        #[cfg(debug_assertions)]
        {
            Some(Self::load_builtin_from(id, embedded, crate::dev_resources_dir().as_deref()))
        }
        #[cfg(not(debug_assertions))]
        {
            Some(serde_json::from_str(embedded).expect("bundled theme is valid"))
        }
    }

    #[cfg(debug_assertions)]
    fn load_builtin_from(id: &str, embedded: &str, dev_dir: Option<&std::path::Path>) -> Self {
        if let Some(dir) = dev_dir {
            let path = dir.join("themes").join(format!("{id}.json"));
            match std::fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<Self>(&text) {
                    Ok(theme) => return theme,
                    Err(e) => eprintln!("dev theme {} invalid, using bundled: {e}", path.display()),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => eprintln!("dev theme {} unreadable, using bundled: {e}", path.display()),
            }
        }
        serde_json::from_str(embedded).expect("bundled theme is valid")
    }

    /// The built-in palette `id`, or the default one when the id is unknown.
    pub fn resolve(id: &str) -> Self {
        Self::builtin(id).unwrap_or_else(|| Self::builtin(DEFAULT_THEME_ID).expect("default theme exists"))
    }

    pub fn is_dark(&self) -> bool {
        self.scheme == "dark"
    }
}

#[cfg(test)]
pub(crate) fn kebab(camel: &str) -> String {
    let mut out = String::with_capacity(camel.len() + 4);
    for c in camel.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_hex_color(v: &str) -> bool {
        (v.len() == 7 || v.len() == 9) && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit())
    }

    fn palettes() -> Vec<Theme> {
        CHOICES.iter().filter(|id| **id != ADAPTIVE_ID).map(|id| Theme::builtin(id).unwrap()).collect()
    }

    #[test]
    fn frost_matches_the_v9_tokens() {
        let t = Theme::resolve(DEFAULT_THEME_ID);
        assert_eq!(t.material, Materials { window: Material::Mica, dock: Material::Solid });
        assert_eq!(t.color["surface"], "#ECEFF3F2");
        assert_eq!(t.color["surfaceTop"], "#F6F7F9");
        assert_eq!(t.color["highlight"], "#FFFFFFCC");
        assert_eq!(t.color["accent"], "#2F6BEB");
        assert_eq!(t.color["accentGlow"], "#2F6BEB1A");
        assert_eq!(t.radius["window"], "8px");
        assert!(!t.is_dark());
    }

    #[test]
    fn every_palette_has_the_same_valid_tokens() {
        let all = palettes();
        for t in &all {
            // `wellGlow` is an opacity, not a color.
            assert!(t.color.iter().filter(|(k, _)| *k != "wellGlow").all(|(_, v)| is_hex_color(v)), "{}", t.id);
            assert!(t.color["wellGlow"].parse::<f32>().is_ok_and(|o| (0.0..=1.0).contains(&o)), "{}", t.id);
            assert_eq!(t.color.keys().collect::<Vec<_>>(), all[0].color.keys().collect::<Vec<_>>(), "{}", t.id);
            assert_eq!(t.shadow.keys().collect::<Vec<_>>(), all[0].shadow.keys().collect::<Vec<_>>(), "{}", t.id);
            assert_eq!(t.motion.keys().collect::<Vec<_>>(), all[0].motion.keys().collect::<Vec<_>>(), "{}", t.id);
            assert_eq!(t.id, Theme::resolve(&t.id).id);
        }
        assert_eq!(
            all.iter().take(3).map(|t| t.material.window).collect::<Vec<_>>(),
            [Material::Mica, Material::MicaAlt, Material::Solid]
        );
    }

    #[test]
    fn css_variables_are_kebab_case() {
        let vars = crate::tokens::ResolvedTheme::of_palette(&Theme::resolve(DEFAULT_THEME_ID)).css_variables();
        assert!(vars.contains(&("--zuno-color-text-primary".into(), "#141922".into())));
        assert!(vars.contains(&("--zuno-radius-control".into(), "4px".into())));
        assert!(vars.iter().any(|(k, _)| k == "--zuno-shadow-card-raised"));
        assert!(vars.iter().any(|(k, _)| k == "--zuno-font-size-body"));
    }

    #[test]
    fn unknown_and_retired_themes_fall_back_to_frost() {
        assert_eq!(Theme::resolve("nope").id, DEFAULT_THEME_ID);
        assert_eq!(ThemeChoice::parse(LEGACY_THEME_ID, &[]), ThemeChoice::Fixed(DEFAULT_THEME_ID));
        assert_eq!(ThemeChoice::parse("midnight", &[]).resolve(false, &[]).id, "midnight");
        assert_eq!(ThemeChoice::parse("user-gone", &[]), ThemeChoice::Fixed(DEFAULT_THEME_ID));
    }

    #[test]
    fn adaptive_follows_the_windows_mode() {
        let adaptive = ThemeChoice::parse(ADAPTIVE_ID, &[]);
        assert!(adaptive.follows_system());
        assert_eq!(adaptive.resolve(false, &[]).id, "frost");
        assert_eq!(adaptive.resolve(true, &[]).id, "graphite");
        assert!(!ThemeChoice::parse("graphite", &[]).follows_system());
    }

    #[test]
    fn user_themes_resolve_over_their_base() {
        let mut current = Theme::resolve("graphite");
        current.color.insert("accent".into(), "#E5583E".into());
        let user = UserTheme::capture("user-ember", "Ember", "graphite", &current);
        let choice = ThemeChoice::parse("user-ember", std::slice::from_ref(&user));
        assert_eq!(choice, ThemeChoice::User("user-ember".into()));
        let theme = choice.resolve(false, std::slice::from_ref(&user));
        assert_eq!(
            (theme.id.as_str(), theme.color["accent"].as_str(), theme.scheme.as_str()),
            ("user-ember", "#E5583E", "dark")
        );
        assert_eq!(choice.base(false, &[user]), "graphite");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn dev_disk_override_loads_and_falls_back_safely() {
        let dir = std::env::temp_dir().join(format!("zuno-dev-theme-test-{}", std::process::id()));
        let themes_dir = dir.join("themes");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&themes_dir).unwrap();

        // Missing file falls back to the embedded palette.
        let missing = Theme::load_builtin_from(DEFAULT_THEME_ID, FROST, Some(&dir));
        assert_eq!(missing.color["accent"], "#2F6BEB");

        // Valid JSON on disk overrides the embedded palette.
        let edited = FROST.replace("#2F6BEB", "#FF3366");
        std::fs::write(themes_dir.join("frost.json"), edited).unwrap();
        let overridden = Theme::load_builtin_from(DEFAULT_THEME_ID, FROST, Some(&dir));
        assert_eq!(overridden.color["accent"], "#FF3366");

        // Malformed JSON (e.g. mid-save) falls back cleanly without panicking.
        std::fs::write(themes_dir.join("frost.json"), "{ invalid json").unwrap();
        let recovered = Theme::load_builtin_from(DEFAULT_THEME_ID, FROST, Some(&dir));
        assert_eq!(recovered.color["accent"], "#2F6BEB");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
