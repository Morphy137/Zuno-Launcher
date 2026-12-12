//! The UI glyph set as embedded SVG, for any Rust UI.
//!
//! The standalone files in `resources/icons/<set>/<name>.svg` are the source; `table.rs` embeds
//! them (a new glyph is a new file plus its line there). Paths served by [`asset`] and [`list`] are
//! relative to `resources/` (`icons/solar/search.svg`), which is what a GPUI `AssetSource`
//! expects: `load` calls [`asset`] and `list` calls [`list`].
//!
//! Two sets: Solar Bold Duotone (every glyph, `currentColor`, duotone layer at 50 % opacity) and
//! Fluent Color (the "lit" version some glyphs have, with its own colors).

mod agents;
mod logos;
mod table;
mod usage;

use crate::config::IconStyle;

/// Directory of the embedded files, relative to `resources/`.
pub const ASSET_ROOT: &str = "icons";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconSet {
    /// Monochrome glyphs in the surrounding text color.
    Solar,
    /// Colored glyphs shown while an item is selected or active.
    FluentColor,
}

impl IconSet {
    pub const ALL: [IconSet; 2] = [IconSet::Solar, IconSet::FluentColor];

    pub fn dir(self) -> &'static str {
        match self {
            Self::Solar => "solar",
            Self::FluentColor => "fluent-color",
        }
    }
}

fn entries(set: IconSet) -> impl Iterator<Item = (&'static str, &'static [u8])> {
    table::GLYPHS.iter().filter(move |(dir, ..)| *dir == set.dir()).map(|&(_, name, svg)| (name, svg))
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
    format!("{ASSET_ROOT}/{}/{name}.svg", set.dir())
}

/// The bytes behind an asset path such as `icons/solar/search.svg`.
pub fn asset(path: &str) -> Option<&'static [u8]> {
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
    let set = IconSet::ALL.into_iter().find(|s| s.dir() == dir)?;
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
    bytes(IconSet::Solar, name)?;
    let lit = has_lit(name);
    let look = |set, tinted| Some(GlyphLook { set, tinted });
    match (style, lit, on) {
        (IconStyle::Color, true, _) | (IconStyle::Highlight, true, true) => look(IconSet::FluentColor, false),
        (_, _, true) => look(IconSet::Solar, true),
        _ => look(IconSet::Solar, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_a_standalone_svg_document() {
        for set in IconSet::ALL {
            assert!(names(set).count() > 0);
            for name in names(set) {
                let svg = svg(set, name).unwrap_or_else(|| panic!("{set:?} {name} is not UTF-8"));
                assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\""), "{name}");
                assert!(svg.trim_end().ends_with("</svg>") && svg.contains("<path"), "{name}");
                let doc = roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{set:?} {name}: {e}"));
                assert_eq!(doc.root_element().tag_name().name(), "svg");
            }
        }
    }

    #[test]
    fn solar_has_every_glyph_and_fluent_only_the_lit_ones() {
        let solar: Vec<_> = names(IconSet::Solar).collect();
        assert_eq!(solar.len(), 88);
        assert!(solar.contains(&"plus") && solar.contains(&"search") && solar.contains(&"settings"));
        let lit: Vec<_> = names(IconSet::FluentColor).collect();
        assert!(lit.iter().all(|n| solar.contains(n)));
        assert!(has_lit("settings") && has_lit("calendar") && !has_lit("search") && !has_lit("nope"));
        let mut unique = solar.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), solar.len(), "glyph names are unique");
    }

    #[test]
    fn lookup_by_set_name_and_asset_path_agree() {
        let by_name = bytes(IconSet::Solar, "search").unwrap();
        assert_eq!(asset("icons/solar/search.svg"), Some(by_name));
        assert_eq!(asset_path(IconSet::FluentColor, "apps"), "icons/fluent-color/apps.svg");
        assert!(asset("icons/fluent-color/apps.svg").is_some());
        for bad in ["", "icons", "icons/solar", "icons/solar/nope.svg", "icons/other/search.svg", "solar/search.svg"] {
            assert_eq!(asset(bad), None, "{bad}");
        }
        assert_eq!(bytes(IconSet::Solar, "nope"), None);
        assert_eq!(bytes(IconSet::FluentColor, "search"), None);
    }

    #[test]
    fn list_returns_the_paths_an_asset_source_serves() {
        let all = list("icons");
        assert_eq!(all.len(), names(IconSet::Solar).count() + names(IconSet::FluentColor).count());
        assert!(all.iter().all(|p| asset(p).is_some()), "every listed path loads");
        assert_eq!(list("icons/solar/").len(), 88);
        assert!(list("icons/fluent-color").iter().all(|p| p.starts_with("icons/fluent-color/")));
        assert!(list("icon").is_empty() && list("icons/other").is_empty() && list("").is_empty());
    }

    #[test]
    fn glyphs_light_up_per_the_icon_style() {
        let look = |name, style, on| glyph_look(name, style, on);
        let (solar, fluent) = (IconSet::Solar, IconSet::FluentColor);
        // Settings has a Fluent Color version, search does not.
        assert_eq!(look("settings", IconStyle::Highlight, false), Some(GlyphLook { set: solar, tinted: false }));
        assert_eq!(look("settings", IconStyle::Highlight, true), Some(GlyphLook { set: fluent, tinted: false }));
        assert_eq!(look("settings", IconStyle::Color, false), Some(GlyphLook { set: fluent, tinted: false }));
        assert_eq!(look("settings", IconStyle::Mono, true), Some(GlyphLook { set: solar, tinted: true }));
        assert_eq!(look("settings", IconStyle::Mono, false), Some(GlyphLook { set: solar, tinted: false }));
        for style in [IconStyle::Highlight, IconStyle::Color, IconStyle::Mono] {
            assert_eq!(look("search", style, true), Some(GlyphLook { set: solar, tinted: true }), "{style:?}");
            assert_eq!(look("search", style, false), Some(GlyphLook { set: solar, tinted: false }), "{style:?}");
        }
        assert_eq!(look("nope", IconStyle::Highlight, true), None);
    }
}
