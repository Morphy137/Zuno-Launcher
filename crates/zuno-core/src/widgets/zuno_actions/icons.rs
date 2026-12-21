//! Solar Linear glyphs of the Zuno actions widget (480 Design, CC BY 4.0), exported from the
//! design. Kept apart from [`crate::icons`]' table: only this widget draws them.

/// Asset folder of the glyphs, as an `AssetSource` path prefix.
pub const ROOT: &str = "icons/actions/";

/// `(name, SVG bytes)` of every glyph.
pub const GLYPHS: &[(&str, &[u8])] = &[
    ("addCircle", include_bytes!("../../../../../resources/icons/actions/addCircle.svg")),
    ("alignBottom", include_bytes!("../../../../../resources/icons/actions/alignBottom.svg")),
    ("alignLeft", include_bytes!("../../../../../resources/icons/actions/alignLeft.svg")),
    ("alignRight", include_bytes!("../../../../../resources/icons/actions/alignRight.svg")),
    ("alignTop", include_bytes!("../../../../../resources/icons/actions/alignTop.svg")),
    ("checkRead", include_bytes!("../../../../../resources/icons/actions/checkRead.svg")),
    ("code", include_bytes!("../../../../../resources/icons/actions/code.svg")),
    ("eyeClosed", include_bytes!("../../../../../resources/icons/actions/eyeClosed.svg")),
    ("folder", include_bytes!("../../../../../resources/icons/actions/folder.svg")),
    ("fullScreen", include_bytes!("../../../../../resources/icons/actions/fullScreen.svg")),
    ("hand", include_bytes!("../../../../../resources/icons/actions/hand.svg")),
    ("home", include_bytes!("../../../../../resources/icons/actions/home.svg")),
    ("keyboard", include_bytes!("../../../../../resources/icons/actions/keyboard.svg")),
    ("layers", include_bytes!("../../../../../resources/icons/actions/layers.svg")),
    ("link", include_bytes!("../../../../../resources/icons/actions/link.svg")),
    ("lock", include_bytes!("../../../../../resources/icons/actions/lock.svg")),
    ("maximize", include_bytes!("../../../../../resources/icons/actions/maximize.svg")),
    ("minimize", include_bytes!("../../../../../resources/icons/actions/minimize.svg")),
    ("moon", include_bytes!("../../../../../resources/icons/actions/moon.svg")),
    ("search", include_bytes!("../../../../../resources/icons/actions/search.svg")),
    ("settings", include_bytes!("../../../../../resources/icons/actions/settings.svg")),
    ("shapes", include_bytes!("../../../../../resources/icons/actions/shapes.svg")),
    ("sidebar", include_bytes!("../../../../../resources/icons/actions/sidebar.svg")),
    ("transfer", include_bytes!("../../../../../resources/icons/actions/transfer.svg")),
    ("trash", include_bytes!("../../../../../resources/icons/actions/trash.svg")),
    ("undo", include_bytes!("../../../../../resources/icons/actions/undo.svg")),
    ("widgets", include_bytes!("../../../../../resources/icons/actions/widgets.svg")),
];

/// The bytes behind a path such as `icons/actions/moon.svg`.
pub fn asset(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix(ROOT)?.strip_suffix(".svg")?;
    GLYPHS.iter().find(|(n, _)| *n == name).map(|(_, svg)| *svg)
}
