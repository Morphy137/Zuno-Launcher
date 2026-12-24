//! The asset source of every Zuno window: the embedded glyph SVGs (`icons/<set>/<name>.svg`) and
//! the cached catalog app icons (`catalog/<file>.png`, read from `%LOCALAPPDATA%\Zuno\icons`).

use std::{borrow::Cow, path::PathBuf};

use anyhow::Result;
use zuno_core::{catalog::CatalogCache, icons};
use zuno_shell::gpui::{AssetSource, SharedString};

/// Path prefix of the catalog icon cache.
pub const CATALOG_ROOT: &str = "catalog";

pub struct Assets {
    catalog_icons: Option<PathBuf>,
}

impl Assets {
    /// Serves catalog icons from `catalog_icons` (`None`: only glyphs).
    pub fn new(catalog_icons: Option<PathBuf>) -> Self {
        Self { catalog_icons }
    }

    /// Catalog icons from the default cache, `%LOCALAPPDATA%\Zuno\icons`.
    pub fn with_default_catalog() -> Self {
        Self::new(CatalogCache::default_dir().map(|dir| CatalogCache::new(dir).icons_dir()))
    }

    /// The cached icon file of `path` (`catalog/<file>`), refusing anything that could leave the
    /// directory.
    fn catalog_file(&self, path: &str) -> Option<PathBuf> {
        let file = path.strip_prefix(CATALOG_ROOT)?.strip_prefix('/')?;
        let safe = !file.is_empty() && file.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        (safe && !file.starts_with('.')).then(|| self.catalog_icons.as_ref().map(|dir| dir.join(file)))?
    }
}

/// `catalog/<file>`: the asset path of a cached catalog icon file.
pub fn catalog_path(file: &str) -> SharedString {
    format!("{CATALOG_ROOT}/{file}").into()
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = icons::asset(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        let Some(file) = self.catalog_file(path) else { return Ok(None) };
        // Only packaged apps have a `-light` icon; the others use their one icon in both schemes
        // (as the Tauri icon route does).
        let dark = path.strip_suffix("-light.png").and_then(|stem| self.catalog_file(&format!("{stem}.png")));
        for candidate in std::iter::once(file).chain(dark) {
            match std::fs::read(candidate) {
                Ok(bytes) => return Ok(Some(Cow::Owned(bytes))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(None)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(icons::list(path).into_iter().map(SharedString::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_glyphs_and_lists_them() {
        let assets = Assets::new(None);
        let svg = assets.load("icons/phosphor/solar/search.svg").unwrap().unwrap();
        assert!(svg.starts_with(b"<svg"));
        assert!(assets.load("icons/phosphor/solar/nope.svg").unwrap().is_none());
        assert!(assets.list("icons/phosphor/solar").unwrap().iter().any(|p| p == "icons/phosphor/solar/search.svg"));
    }

    #[test]
    fn bare_control_glyphs_have_no_translucent_backplates() {
        let assets = Assets::new(None);
        let glyphs = [
            "actions/minimize",
            "agents/close",
            "solar/cancel",
            "solar/close",
            "solar/plus",
            "actions/checkRead",
            "solar/dragHandle",
            "usage/handle",
            "actions/fullScreen",
            "solar/corners",
            "solar/fullScreen",
            "agents/check",
            "agents/tick",
            "solar/check",
            "agents/restart",
            "logos/rerun",
            "solar/power",
            "solar/refreshCircleLine",
            "solar/reset",
            "solar/sync",
            "discord/dots",
            "solar/more",
            "actions/maximize",
            "actions/restore",
            "solar/chevronDown",
            "solar/chevronLeft",
            "solar/chevronRight",
            "solar/arrowDown",
            "solar/arrowUp",
            "solar/arrowUpRight",
            "solar/back",
            "solar/dragLines",
            "actions/transfer",
        ];
        for family in ["phosphor", "tabler"] {
            for glyph in glyphs {
                let path = format!("icons/{family}/{glyph}.svg");
                let svg = assets.load(&path).unwrap().unwrap();
                let svg = std::str::from_utf8(&svg).unwrap();
                assert!(svg.contains("<path"), "{path} has no glyph");
                assert!(!svg.contains("opacity="), "{path} has a translucent backplate");
            }
        }
    }

    #[test]
    fn catalog_icons_come_from_the_cache_dir_only() {
        let dir = std::env::temp_dir().join(format!("zuno-ui-assets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("abc-1f-32.png"), b"png").unwrap();
        let assets = Assets::new(Some(dir.clone()));
        assert_eq!(assets.load(&catalog_path("abc-1f-32.png")).unwrap().as_deref(), Some(&b"png"[..]));
        assert!(assets.load("catalog/missing-32.png").unwrap().is_none());
        assert_eq!(assets.load("catalog/abc-1f-32-light.png").unwrap().as_deref(), Some(&b"png"[..]));
        for bad in ["catalog/../secret.png", "catalog/a/b.png", "catalog/", "catalog/.hidden", r"catalogx.png"] {
            assert!(assets.catalog_file(bad).is_none(), "{bad}");
        }
        assert!(Assets::new(None).load("catalog/abc-1f-32.png").unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
