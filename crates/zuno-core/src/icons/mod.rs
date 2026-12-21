//! Bundled Phosphor Duotone and Tabler Outline glyphs and legacy auxiliary assets.
//! Paths are relative to `resources/` and are served without network access.

mod agents;
mod logos;
mod styled;
mod table;
mod usage;

use crate::config::IconStyle;

/// Directory of the embedded files, relative to `resources/`.
pub const ASSET_ROOT: &str = "icons";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconSet {
    /// Monochrome glyphs in the surrounding text color.
    Solar,
    Phosphor,
    Tabler,
    /// Colored glyphs shown while an item is selected or active.
    FluentColor,
}

impl IconSet {
    pub const ALL: [IconSet; 2] = [IconSet::Phosphor, IconSet::Tabler];

    pub fn dir(self) -> &'static str {
        match self {
            Self::Solar => "solar",
            Self::Phosphor => "phosphor",
            Self::Tabler => "tabler",
            Self::FluentColor => "fluent-color",
        }
    }
}

fn entries(set: IconSet) -> impl Iterator<Item = (&'static str, &'static [u8])> {
    table::GLYPHS.iter().filter(move |(dir, ..)| *dir == set.dir()).map(|&(_, name, svg)| (name, svg)).chain(
        styled::GLYPHS
            .iter()
            .filter(move |(dir, group, ..)| *dir == set.dir() && *group == "solar")
            .map(|&(_, _, name, svg)| (name, svg)),
    )
}

/// The SVG bytes of glyph `name` in `set`.
pub fn bytes(set: IconSet, name: &str) -> Option<&'static [u8]> {
    entries(set).find(|(n, _)| *n == name).map(|(_, svg)| svg)
}

/// The SVG document of glyph `name` in `set`.
pub fn svg(set: IconSet, name: &str) -> Option<&'static str> {
    bytes(set, name).and_then(|b| std::str::from_utf8(b).ok())
}

/// Every glyph name of `set`.
pub fn names(set: IconSet) -> impl Iterator<Item = &'static str> {
    entries(set).map(|(name, _)| name)
}

/// Whether the glyph has a Fluent Color (lit) version.
pub fn has_lit(name: &str) -> bool {
    bytes(IconSet::FluentColor, name).is_some()
}

/// `icons/<set>/<name>.svg`
pub fn asset_path(set: IconSet, name: &str) -> String {
    if matches!(set, IconSet::Phosphor | IconSet::Tabler) {
        format!("{ASSET_ROOT}/{}/solar/{name}.svg", set.dir())
    } else {
        format!("{ASSET_ROOT}/{}/{name}.svg", set.dir())
    }
}

/// Path for a glyph in a bundled style and semantic group.
pub fn style_path(style: IconStyle, group: &str, name: &str) -> String {
    let dir = match style {
        IconStyle::Phosphor => "phosphor",
        IconStyle::Tabler => "tabler",
    };
    format!("icons/{dir}/{group}/{name}.svg")
}

/// The bytes behind an asset path such as `icons/solar/search.svg`.
pub fn asset(path: &str) -> Option<&'static [u8]> {
    if let Some(rest) = path.strip_prefix("icons/") {
        if let Some((style, rest)) = rest.split_once('/') {
            if let Some((group, file)) = rest.split_once('/') {
                if let Some(name) = file.strip_suffix(".svg") {
                    if let Some((_, _, _, svg)) =
                        styled::GLYPHS.iter().find(|(s, g, n, _)| *s == style && *g == group && *n == name)
                    {
                        return Some(svg);
                    }
                }
            }
        }
    }
    if let Some(svg) = usage::asset(path).or_else(|| agents::asset(path)).or_else(|| logos::asset(path)) {
        return Some(svg);
    }
    if let Some(svg) = crate::widgets::subs::presets::asset(path) {
        return Some(svg);
    }
    if let Some(svg) = crate::discord::icons::asset(path) {
        return Some(svg);
    }
    // Glyphs the Zuno actions widget brings with it, outside the two sets.
    if let Some(bytes) = crate::widgets::zuno_actions::icons::asset(path) {
        return Some(bytes);
    }
    let rest = path.strip_prefix(ASSET_ROOT)?.strip_prefix('/')?;
    let (dir, file) = rest.split_once('/')?;
    let set = [IconSet::Solar, IconSet::FluentColor].into_iter().find(|s| s.dir() == dir)?;
    bytes(set, file.strip_suffix(".svg")?)
}

/// Asset paths under `dir` (`icons`, `icons/solar` or `icons/fluent-color`; a trailing slash is
/// fine), in table order.
pub fn list(dir: &str) -> Vec<String> {
    let dir = dir.trim_end_matches('/');
    IconSet::ALL
        .into_iter()
        .flat_map(|set| names(set).map(move |name| asset_path(set, name)))
        .filter(|path| path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/')))
        .collect()
}

/// How a glyph is drawn: from which set, and whether it takes the accent (`accentGlyph` plus a
/// soft `accentGlow`, drawn 8 % larger) because it has no colored version to light up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphLook {
    pub set: IconSet,
    pub tinted: bool,
}

/// The choice `Glyph.svelte` leaves to CSS, per Personalization › Icons: `on` is a selected,
/// active or toggled item. `None` when the glyph does not exist.
pub fn glyph_look(name: &str, style: IconStyle, on: bool) -> Option<GlyphLook> {
    let set = match style {
        IconStyle::Phosphor => IconSet::Phosphor,
        IconStyle::Tabler => IconSet::Tabler,
    };
    bytes(set, name)?;
    Some(GlyphLook { set, tinted: on })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_styles_migrate() {
        for value in ["highlight", "color", "mono"] {
            let style: IconStyle = serde_json::from_value(serde_json::json!(value)).unwrap();
            assert_eq!(style, IconStyle::Phosphor);
        }
    }
    #[test]
    fn all_styled_assets_are_valid() {
        for &(style, group, name, svg) in styled::GLYPHS {
            let path = format!("icons/{style}/{group}/{name}.svg");
            assert_eq!(asset(&path), Some(svg));
            roxmltree::Document::parse(std::str::from_utf8(svg).unwrap()).unwrap();
        }
    }
}
