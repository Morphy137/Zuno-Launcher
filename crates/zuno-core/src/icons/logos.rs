//! The GitHub mark and small glyphs of the GitHub and Service status widgets, under `icons/logos/`.
//! The mark comes from Simple Icons (CC0); the trademark belongs to its owner (see
//! `resources/icons/logos/NOTICE.md`). Drawn with a flat tint.

const GLYPHS: &[(&str, &[u8])] = &[
    ("github", include_bytes!("../../../../resources/icons/logos/github.svg")),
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
