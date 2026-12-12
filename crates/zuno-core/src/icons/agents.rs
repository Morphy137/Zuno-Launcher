//! Glyphs only the Agents widget draws, under `icons/agents/`: Solar Linear and Bold by 480 Design
//! (CC BY 4.0), Material Design Icons (Apache 2.0) and the agent marks from Simple Icons (CC0).
//! Drawn with a flat tint.

const GLYPHS: &[(&str, &[u8])] = &[
    ("claude", include_bytes!("../../../../resources/icons/agents/claude.svg")),
    ("openai", include_bytes!("../../../../resources/icons/agents/openai.svg")),
    ("gemini", include_bytes!("../../../../resources/icons/agents/gemini.svg")),
    ("handshake", include_bytes!("../../../../resources/icons/agents/handshake.svg")),
    ("check", include_bytes!("../../../../resources/icons/agents/check.svg")),
    ("close", include_bytes!("../../../../resources/icons/agents/close.svg")),
    ("shield", include_bytes!("../../../../resources/icons/agents/shield.svg")),
    ("open", include_bytes!("../../../../resources/icons/agents/open.svg")),
    ("clock", include_bytes!("../../../../resources/icons/agents/clock.svg")),
    ("files", include_bytes!("../../../../resources/icons/agents/files.svg")),
    ("pen", include_bytes!("../../../../resources/icons/agents/pen.svg")),
    ("console", include_bytes!("../../../../resources/icons/agents/console.svg")),
    ("search", include_bytes!("../../../../resources/icons/agents/search.svg")),
    ("folder", include_bytes!("../../../../resources/icons/agents/folder.svg")),
    ("checkCircle", include_bytes!("../../../../resources/icons/agents/checkCircle.svg")),
    ("minusCircle", include_bytes!("../../../../resources/icons/agents/minusCircle.svg")),
    ("restart", include_bytes!("../../../../resources/icons/agents/restart.svg")),
    ("tick", include_bytes!("../../../../resources/icons/agents/tick.svg")),
    ("readFiles", include_bytes!("../../../../resources/icons/agents/readFiles.svg")),
    ("runTests", include_bytes!("../../../../resources/icons/agents/runTests.svg")),
    ("editFiles", include_bytes!("../../../../resources/icons/agents/pen.svg")),
    ("otherCommands", include_bytes!("../../../../resources/icons/agents/otherCommands.svg")),
    ("network", include_bytes!("../../../../resources/icons/agents/network.svg")),
    ("destructive", include_bytes!("../../../../resources/icons/agents/destructive.svg")),
];

/// The bytes of `icons/agents/<name>.svg`.
pub(super) fn asset(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix("icons/agents/")?.strip_suffix(".svg")?;
    GLYPHS.iter().find(|(n, _)| *n == name).map(|&(_, svg)| svg)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_glyph_parses_and_is_served() {
        for (name, svg) in super::GLYPHS {
            let text = std::str::from_utf8(svg).unwrap();
            roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(super::super::asset(&format!("icons/agents/{name}.svg")).is_some());
        }
    }
}
