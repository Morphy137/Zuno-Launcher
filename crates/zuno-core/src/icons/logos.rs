//! Brand marks and small glyphs of the GitHub and Service status widgets, under `icons/logos/`.
//! The marks come from Simple Icons (CC0); their trademarks belong to their owners (see
//! `resources/icons/logos/NOTICE.md`). Drawn with a flat tint.

const GLYPHS: &[(&str, &[u8])] = &[
    ("claude", include_bytes!("../../../../resources/icons/logos/claude.svg")),
    ("github", include_bytes!("../../../../resources/icons/logos/github.svg")),
    ("discord", include_bytes!("../../../../resources/icons/logos/discord.svg")),
    ("openai", include_bytes!("../../../../resources/icons/logos/openai.svg")),
    ("cloudflare", include_bytes!("../../../../resources/icons/logos/cloudflare.svg")),
    ("globe", include_bytes!("../../../../resources/icons/logos/globe.svg")),
    ("pulse", include_bytes!("../../../../resources/icons/logos/pulse.svg")),
    ("merge", include_bytes!("../../../../resources/icons/logos/merge.svg")),
    ("branch", include_bytes!("../../../../resources/icons/logos/branch.svg")),
    ("rerun", include_bytes!("../../../../resources/icons/logos/rerun.svg")),
    ("comment", include_bytes!("../../../../resources/icons/logos/comment.svg")),
    ("users", include_bytes!("../../../../resources/icons/logos/users.svg")),
    ("issue", include_bytes!("../../../../resources/icons/logos/issue.svg")),
    ("eye", include_bytes!("../../../../resources/icons/logos/eye.svg")),
    ("edit", include_bytes!("../../../../resources/icons/logos/edit.svg")),
    ("failed", include_bytes!("../../../../resources/icons/logos/failed.svg")),
    ("passed", include_bytes!("../../../../resources/icons/logos/passed.svg")),
];

/// The bytes of `icons/logos/<name>.svg`.
pub(super) fn asset(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix("icons/logos/")?.strip_suffix(".svg")?;
    GLYPHS.iter().find(|(n, _)| *n == name).map(|&(_, svg)| svg)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_glyph_parses_and_is_served() {
        for (name, svg) in super::GLYPHS {
            let text = std::str::from_utf8(svg).unwrap();
            roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(super::super::asset(&format!("icons/logos/{name}.svg")).is_some());
        }
    }
}
