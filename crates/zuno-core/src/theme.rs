//! Theme tokens. The UI reads only these (as CSS custom properties); Rust reads the materials.
//! Built-in themes live in `resources/themes` as JSON so user themes can share the format later.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const DEFAULT_THEME_ID: &str = "fluent-light";

const FLUENT_LIGHT: &str = include_str!("../../../resources/themes/fluent-light.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Material {
    /// DWM Mica backdrop: rectangular windows only (DWM ignores window regions).
    Mica,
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
    /// `light` or `dark`; drives CSS `color-scheme`.
    pub scheme: String,
    pub material: Materials,
    /// `color` or `mono` app icons.
    pub icon_mode: String,
    pub font: BTreeMap<String, String>,
    pub radius: BTreeMap<String, String>,
    pub color: BTreeMap<String, String>,
    /// Durations and easings; animations run only on interaction (idle stays at zero CPU).
    #[serde(default)]
    pub motion: BTreeMap<String, String>,
}

impl Theme {
    pub fn builtin(id: &str) -> Option<Self> {
        match id {
            DEFAULT_THEME_ID => Some(serde_json::from_str(FLUENT_LIGHT).expect("bundled theme is valid")),
            _ => None,
        }
    }

    /// The configured theme, or the default one when the id is unknown.
    pub fn resolve(id: &str) -> Self {
        Self::builtin(id).unwrap_or_else(|| Self::builtin(DEFAULT_THEME_ID).expect("default theme exists"))
    }

    /// `(--zuno-<group>-<kebab-key>, value)` pairs, e.g. `--zuno-color-text-primary`.
    pub fn css_variables(&self) -> Vec<(String, String)> {
        [("font", &self.font), ("radius", &self.radius), ("color", &self.color), ("motion", &self.motion)]
            .into_iter()
            .flat_map(|(group, tokens)| {
                tokens.iter().map(move |(k, v)| (format!("--zuno-{group}-{}", kebab(k)), v.clone()))
            })
            .collect()
    }
}

fn kebab(camel: &str) -> String {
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

    #[test]
    fn fluent_light_matches_the_v6_tokens() {
        let t = Theme::resolve(DEFAULT_THEME_ID);
        assert_eq!(t.material, Materials { window: Material::Mica, dock: Material::Solid });
        assert_eq!(t.color["surface"], "#F3F3F3F2");
        assert_eq!(t.color["card"], "#FFFFFFB3");
        assert_eq!(t.color["accent"], "#0067C0");
        assert_eq!(t.radius["window"], "8px");
        assert_eq!(t.radius["control"], "4px");
        assert!(t.color.values().all(|v| is_hex_color(v)));
    }

    #[test]
    fn css_variables_are_kebab_case() {
        let vars = Theme::resolve(DEFAULT_THEME_ID).css_variables();
        assert!(vars.contains(&("--zuno-color-text-primary".into(), "#1A1A1A".into())));
        assert!(vars.contains(&("--zuno-radius-control".into(), "4px".into())));
        assert!(vars.iter().any(|(k, _)| k == "--zuno-font-size-body"));
    }

    #[test]
    fn unknown_theme_falls_back_to_default() {
        assert_eq!(Theme::resolve("nope").id, DEFAULT_THEME_ID);
    }
}
