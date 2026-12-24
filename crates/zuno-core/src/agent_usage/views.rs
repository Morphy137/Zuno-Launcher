//! The tab each surface shows, kept across restarts. Local to this PC, not part of the config.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum View {
    #[default]
    Usage,
    Limits,
    Costs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Views {
    pub panel: View,
    pub desktop: View,
}

impl Views {
    fn file() -> Option<std::path::PathBuf> {
        crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("agent-usage-views.json"))
    }

    pub fn load() -> Self {
        Self::file().map(|file| Self::load_from(&file)).unwrap_or_default()
    }

    fn load_from(file: &std::path::Path) -> Self {
        std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(file) = Self::file() {
            self.save_to(&file);
        }
    }

    fn save_to(&self, file: &std::path::Path) {
        let Ok(json) = serde_json::to_vec(self) else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::fsutil::write_atomic(file, &json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_surface_keeps_its_tab() {
        let tmp = crate::fsutil::TempDir::new("usage-views");
        let file = tmp.0.join("local").join("views.json");
        assert_eq!(Views::load_from(&file), Views::default());
        let views = Views { panel: View::Limits, desktop: View::Costs };
        views.save_to(&file);
        assert_eq!(Views::load_from(&file), views);
        std::fs::write(&file, r#"{"panel":"limits","desktop":"radar"}"#).unwrap();
        assert_eq!(Views::load_from(&file), Views::default());
    }
}
