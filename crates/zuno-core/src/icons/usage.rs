//! Glyphs only the Agent usage widget draws, under `icons/usage/`: Solar Linear by 480 Design
//! (CC BY 4.0) and the agent marks from Simple Icons (CC0). Drawn with a flat tint.

const GLYPHS: &[(&str, &[u8])] = &[
    ("claude", include_bytes!("../../../../resources/icons/usage/claude.svg")),
    ("openai", include_bytes!("../../../../resources/icons/usage/openai.svg")),
    ("layers", include_bytes!("../../../../resources/icons/usage/layers.svg")),
    ("chat", include_bytes!("../../../../resources/icons/usage/chat.svg")),
    ("fire", include_bytes!("../../../../resources/icons/usage/fire.svg")),
    ("wallet", include_bytes!("../../../../resources/icons/usage/wallet.svg")),
    ("cache", include_bytes!("../../../../resources/icons/usage/cache.svg")),
    ("leaf", include_bytes!("../../../../resources/icons/usage/leaf.svg")),
    ("trendUp", include_bytes!("../../../../resources/icons/usage/trendUp.svg")),
    ("trendDown", include_bytes!("../../../../resources/icons/usage/trendDown.svg")),
    ("folder", include_bytes!("../../../../resources/icons/usage/folder.svg")),
    ("folders", include_bytes!("../../../../resources/icons/usage/folders.svg")),
    ("handle", include_bytes!("../../../../resources/icons/usage/handle.svg")),
    ("widgets", include_bytes!("../../../../resources/icons/usage/widgets.svg")),
    ("bars", include_bytes!("../../../../resources/icons/usage/bars.svg")),
    ("mix", include_bytes!("../../../../resources/icons/usage/mix.svg")),
    ("pie", include_bytes!("../../../../resources/icons/usage/pie.svg")),
    ("calendar", include_bytes!("../../../../resources/icons/usage/calendar.svg")),
];

/// The bytes of `icons/usage/<name>.svg`.
pub(super) fn asset(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix("icons/usage/")?.strip_suffix(".svg")?;
    GLYPHS.iter().find(|(n, _)| *n == name).map(|&(_, svg)| svg)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_glyph_parses_and_is_served() {
        for (name, svg) in super::GLYPHS {
            let text = std::str::from_utf8(svg).unwrap();
            roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(super::super::asset(&format!("icons/usage/{name}.svg")).is_some());
        }
    }
}
