//! User-made themes: a name, a built-in base palette and the tokens that differ from it. Stored
//! one JSON file per theme in `%APPDATA%\Zuno\themes` (the file name is the theme id) and shared
//! in the same format. Reading is lenient: unknown or invalid tokens are ignored and missing ones
//! fall back to the base theme.

use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::theme::{ADAPTIVE_ID, CHOICES, DEFAULT_THEME_ID, Material, Theme};

/// Version of the theme file format.
pub const FORMAT: u32 = 1;
/// Ids of user themes start with this, so they never collide with a built-in one.
pub const ID_PREFIX: &str = "user-";
pub const NAME_MAX: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct UserTheme {
    pub id: String,
    pub name: String,
    /// A built-in palette id (never Adaptive).
    pub base: String,
    pub material: Option<Material>,
    /// The window's transparency, 0–100; `None` is the material as designed.
    pub transparency: Option<u8>,
    pub color: BTreeMap<String, String>,
    pub radius: BTreeMap<String, String>,
    pub shadow: BTreeMap<String, String>,
}

/// On-disk and exported form.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThemeFile {
    zuno_theme: u32,
    name: String,
    base: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    material: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transparency: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    color: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    radius: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shadow: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ThemeFileError {
    /// Not JSON, or not a Zuno theme.
    Invalid,
    /// Written by a newer Zuno.
    Newer,
    /// The name is empty.
    NoName,
}

impl fmt::Display for ThemeFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "not a Zuno theme",
            Self::Newer => "theme from a newer Zuno",
            Self::NoName => "theme without a name",
        })
    }
}

fn is_color(v: &str) -> bool {
    crate::geometry::parse_hex_color(v).is_some()
}

fn is_radius(v: &str) -> bool {
    v.strip_suffix("px").and_then(|n| n.parse::<f64>().ok()).is_some_and(|n| (0.0..=32.0).contains(&n))
}

/// A `box-shadow` list built only from lengths, colors and `inset`: no `url()`, no other syntax.
fn is_shadow(v: &str) -> bool {
    v.len() <= 240
        && !v.to_ascii_lowercase().contains("url")
        && v.chars().all(|c| c.is_ascii_alphanumeric() || " #.,-%()".contains(c))
}

/// Keeps the tokens the base theme has, with a valid value.
fn known(
    tokens: BTreeMap<String, serde_json::Value>,
    base: &BTreeMap<String, String>,
    valid: fn(&str) -> bool,
) -> BTreeMap<String, String> {
    tokens
        .into_iter()
        .filter_map(|(k, v)| Some((k, v.as_str()?.trim().to_string())))
        .filter(|(k, v)| base.contains_key(k) && valid(v))
        .collect()
}

fn material_of(value: &serde_json::Value) -> Option<Material> {
    serde_json::from_value(value.clone()).ok()
}

impl UserTheme {
    /// Reads a theme file. `id` is the theme's id on this PC (the file name).
    pub fn parse(json: &str, id: &str) -> Result<Self, ThemeFileError> {
        let value: serde_json::Value = serde_json::from_str(json).map_err(|_| ThemeFileError::Invalid)?;
        let version = value.get("zunoTheme").and_then(|v| v.as_u64()).ok_or(ThemeFileError::Invalid)?;
        if version > u64::from(FORMAT) {
            return Err(ThemeFileError::Newer);
        }
        let file: ThemeFile = serde_json::from_value(value).map_err(|_| ThemeFileError::Invalid)?;
        let name: String = file.name.trim().chars().take(NAME_MAX).collect();
        if name.is_empty() {
            return Err(ThemeFileError::NoName);
        }
        let base_id = if file.base != ADAPTIVE_ID && CHOICES.contains(&file.base.as_str()) {
            file.base
        } else {
            DEFAULT_THEME_ID.to_string()
        };
        let base = Theme::resolve(&base_id);
        Ok(Self {
            id: id.to_string(),
            name,
            material: file.material.as_ref().and_then(material_of),
            transparency: file.transparency.and_then(|v| v.as_u64()).map(|v| v.min(100) as u8),
            color: known(file.color, &base.color, is_color),
            radius: known(file.radius, &base.radius, is_radius),
            shadow: known(file.shadow, &base.shadow, is_shadow),
            base: base_id,
        })
    }

    /// The exported / stored form.
    pub fn to_json(&self) -> String {
        let strings = |m: &BTreeMap<String, String>| m.iter().map(|(k, v)| (k.clone(), v.clone().into())).collect();
        let file = ThemeFile {
            zuno_theme: FORMAT,
            name: self.name.clone(),
            base: self.base.clone(),
            material: self.material.map(|m| serde_json::to_value(m).expect("material serializes")),
            transparency: self.transparency.map(Into::into),
            color: strings(&self.color),
            radius: strings(&self.radius),
            shadow: strings(&self.shadow),
        };
        serde_json::to_string_pretty(&file).expect("theme serializes")
    }

    /// The full theme: the base palette with this theme's tokens on top.
    pub fn theme(&self) -> Theme {
        let mut theme = Theme::resolve(&self.base);
        theme.id = self.id.clone();
        if let Some(material) = self.material {
            theme.material.window = material;
        }
        theme.transparency = self.transparency;
        theme.color.extend(self.color.clone());
        theme.radius.extend(self.radius.clone());
        theme.shadow.extend(self.shadow.clone());
        theme
    }

    /// A theme that reproduces `current` (a personalized theme over the built-in `base`, before its
    /// surfaces adapt to the material: [`crate::personalize::plain`]): only the tokens that differ from the base are kept.
    pub fn capture(id: &str, name: &str, base: &str, current: &Theme) -> Self {
        let palette = Theme::resolve(base);
        let diff = |now: &BTreeMap<String, String>, was: &BTreeMap<String, String>| {
            now.iter().filter(|(k, v)| was.get(*k) != Some(v)).map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        Self {
            id: id.to_string(),
            name: name.trim().chars().take(NAME_MAX).collect(),
            base: palette.id.clone(),
            material: (current.material.window != palette.material.window).then_some(current.material.window),
            transparency: current.transparency,
            color: diff(&current.color, &palette.color),
            radius: diff(&current.radius, &palette.radius),
            shadow: diff(&current.shadow, &palette.shadow),
        }
    }
}

/// The themes folder.
pub struct ThemeStore {
    dir: PathBuf,
}

impl ThemeStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Every readable theme, by name. Unreadable files are skipped.
    pub fn list(&self) -> Vec<UserTheme> {
        let Ok(entries) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut themes: Vec<UserTheme> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let path = e.path();
                let id = path.file_stem()?.to_str()?.to_string();
                if path.extension()? != "json" || !is_user_id(&id) {
                    return None;
                }
                UserTheme::parse(&fs::read_to_string(&path).ok()?, &id).ok()
            })
            .collect();
        themes.sort_by_key(|t| t.name.to_lowercase());
        themes
    }

    pub fn save(&self, theme: &UserTheme) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        crate::fsutil::write_atomic(&self.dir.join(format!("{}.json", theme.id)), theme.to_json().as_bytes())
    }

    pub fn delete(&self, id: &str) -> std::io::Result<()> {
        if !is_user_id(id) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        fs::remove_file(self.dir.join(format!("{id}.json")))
    }

    /// A new id for a theme named `name`, unused among `taken`.
    pub fn new_id(name: &str, taken: &[UserTheme]) -> String {
        let slug: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let slug = if slug.is_empty() { "theme".to_string() } else { slug.chars().take(24).collect() };
        let free = |id: &str| !taken.iter().any(|t| t.id == id);
        let first = format!("{ID_PREFIX}{slug}");
        if free(&first) {
            return first;
        }
        (2..).map(|n| format!("{first}-{n}")).find(|id| free(id)).expect("an unused id exists")
    }
}

/// A user theme id: the prefix, then lowercase letters, digits and dashes (it is a file name).
pub fn is_user_id(id: &str) -> bool {
    id.strip_prefix(ID_PREFIX).is_some_and(|rest| {
        !rest.is_empty() && rest.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("zuno-themes-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn unknown_and_invalid_tokens_are_ignored_and_missing_ones_come_from_the_base() {
        let json = r##"{
            "zunoTheme": 1, "name": "  Ocean  ", "base": "graphite", "material": "acrylic",
            "color": { "accent": "#00AACC", "notAToken": "#FFFFFF", "surface": "red", "panel": 3 },
            "radius": { "window": "10px", "control": "99px" },
            "shadow": { "card": "0 1px 2px #00000033", "cardRaised": "url(http://x) 0 0" },
            "font": { "family": "Comic Sans" }
        }"##;
        let t = UserTheme::parse(json, "user-ocean").unwrap();
        assert_eq!(t.name, "Ocean");
        assert_eq!(t.material, Some(Material::Acrylic));
        assert_eq!(t.color.keys().collect::<Vec<_>>(), ["accent"]);
        assert_eq!(t.radius.keys().collect::<Vec<_>>(), ["window"]);
        assert_eq!(t.shadow.keys().collect::<Vec<_>>(), ["card"]);
        let theme = t.theme();
        let graphite = Theme::resolve("graphite");
        assert_eq!(theme.id, "user-ocean");
        assert_eq!(theme.color["accent"], "#00AACC");
        assert_eq!(theme.color["surface"], graphite.color["surface"]);
        assert_eq!(theme.font, graphite.font);
        assert_eq!(theme.color.keys().collect::<Vec<_>>(), graphite.color.keys().collect::<Vec<_>>());
    }

    #[test]
    fn rejects_files_that_are_not_themes() {
        assert_eq!(UserTheme::parse("nope", "user-x"), Err(ThemeFileError::Invalid));
        assert_eq!(UserTheme::parse(r#"{"name":"A","base":"frost"}"#, "user-x"), Err(ThemeFileError::Invalid));
        assert_eq!(
            UserTheme::parse(r#"{"zunoTheme":2,"name":"A","base":"frost"}"#, "user-x"),
            Err(ThemeFileError::Newer)
        );
        assert_eq!(
            UserTheme::parse(r#"{"zunoTheme":1,"name":"  ","base":"frost"}"#, "user-x"),
            Err(ThemeFileError::NoName)
        );
        let unknown_base = UserTheme::parse(r#"{"zunoTheme":1,"name":"A","base":"adaptive"}"#, "user-x").unwrap();
        assert_eq!(unknown_base.base, DEFAULT_THEME_ID);
    }

    #[test]
    fn material_and_transparency_read_leniently() {
        let read = |fields: &str| {
            UserTheme::parse(&format!(r#"{{"zunoTheme":1,"name":"A","base":"frost",{fields}}}"#), "user-a").unwrap()
        };
        let glass = read(r#""material":"liquidGlass","transparency":250"#);
        assert_eq!((glass.material, glass.transparency), (Some(Material::LiquidGlass), Some(100)));
        let newer = read(r#""material":"plasma","transparency":"lots""#);
        assert_eq!((newer.material, newer.transparency), (None, None));
    }

    #[test]
    fn capture_round_trips_through_the_file_format() {
        let mut current = Theme::resolve("midnight");
        current.color.insert("accent".into(), "#E5583E".into());
        current.radius.insert("window".into(), "12px".into());
        current.material.window = Material::Acrylic;
        let saved = UserTheme::capture("user-sunset", "Sunset", "midnight", &current);
        assert_eq!(saved.color.len(), 1);
        let back = UserTheme::parse(&saved.to_json(), "user-sunset").unwrap();
        assert_eq!(back, saved);
        let mut expected = current.clone();
        expected.id = "user-sunset".into();
        assert_eq!(back.theme(), expected);
    }

    #[test]
    fn the_store_lists_saves_and_deletes_by_name() {
        let tmp = TempDir::new("store");
        let store = ThemeStore::new(tmp.0.clone());
        assert!(store.list().is_empty());
        let b = UserTheme::capture("user-b", "beta", "frost", &Theme::resolve("frost"));
        let a = UserTheme::capture("user-a", "Alpha", "graphite", &Theme::resolve("graphite"));
        store.save(&b).unwrap();
        store.save(&a).unwrap();
        fs::write(tmp.0.join("user-broken.json"), "{").unwrap();
        fs::write(tmp.0.join("frost.json"), a.to_json()).unwrap();
        assert_eq!(store.list().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Alpha", "beta"]);
        store.delete("user-a").unwrap();
        assert_eq!(store.list().len(), 1);
        assert!(store.delete("../config").is_err());
    }

    #[test]
    fn new_ids_are_unique_file_safe_slugs() {
        let taken = vec![UserTheme::capture("user-my-theme", "x", "frost", &Theme::resolve("frost"))];
        assert_eq!(ThemeStore::new_id("My Théme!", &taken), "user-my-th-me");
        assert_eq!(ThemeStore::new_id("my theme", &taken), "user-my-theme-2");
        assert_eq!(ThemeStore::new_id("???", &[]), "user-theme");
        assert!(is_user_id(&ThemeStore::new_id("Ocean Blue", &[])));
        assert!(!is_user_id("user-../x") && !is_user_id("frost") && !is_user_id("user-"));
    }
}
