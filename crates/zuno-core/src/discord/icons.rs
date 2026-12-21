//! Glyphs only the Discord widget draws, under `icons/discord/`: the Discord mark (Material
//! Design Icons) and Solar Linear / Bold by 480 Design (CC BY 4.0). Drawn with a flat tint.

const GLYPHS: &[(&str, &[u8])] = &[
    ("discord", include_bytes!("../../../../resources/icons/discord/discord.svg")),
    ("dots", include_bytes!("../../../../resources/icons/discord/dots.svg")),
    ("letter", include_bytes!("../../../../resources/icons/discord/letter.svg")),
    ("mention", include_bytes!("../../../../resources/icons/discord/mention.svg")),
    ("hashtag", include_bytes!("../../../../resources/icons/discord/hashtag.svg")),
    ("gallery", include_bytes!("../../../../resources/icons/discord/gallery.svg")),
];

/// The bytes of `icons/discord/<name>.svg`.
pub fn asset(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix("icons/discord/")?.strip_suffix(".svg")?;
    GLYPHS.iter().find(|(n, _)| *n == name).map(|&(_, svg)| svg)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_glyph_parses_and_is_served() {
        for (name, svg) in super::GLYPHS {
            roxmltree::Document::parse(std::str::from_utf8(svg).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(crate::icons::asset(&format!("icons/discord/{name}.svg")).is_some());
        }
    }
}
