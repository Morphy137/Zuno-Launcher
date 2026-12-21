//! Development resource discovery (`resources/` on disk) for debug live hot-reload.
//! Compiled out in release builds so release binaries use embedded assets with zero overhead.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Directory holding live `themes/` and `locales/` JSON files in debug builds.
/// Checks `ZUNO_DEV_RESOURCES` first, then `<workspace_root>/resources`.
pub fn dev_resources_dir() -> Option<PathBuf> {
    resolve_dev_resources_dir(std::env::var_os("ZUNO_DEV_RESOURCES").as_deref(), Path::new(env!("CARGO_MANIFEST_DIR")))
}

fn resolve_dev_resources_dir(env_override: Option<&OsStr>, manifest_dir: &Path) -> Option<PathBuf> {
    if let Some(raw) = env_override.filter(|v| !v.is_empty()) {
        let path = PathBuf::from(raw);
        return path.is_dir().then_some(path);
    }
    // `CARGO_MANIFEST_DIR` is `<workspace_root>/crates/zuno-core`.
    let path = manifest_dir.parent()?.parent()?.join("resources");
    path.is_dir().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_override_takes_precedence_and_missing_dir_returns_none() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let workspace_resources = manifest.parent().unwrap().parent().unwrap().join("resources");
        assert_eq!(resolve_dev_resources_dir(None, manifest), Some(workspace_resources.clone()));
        assert_eq!(resolve_dev_resources_dir(Some(OsStr::new("")), manifest), Some(workspace_resources));

        let existing = std::env::temp_dir();
        assert_eq!(resolve_dev_resources_dir(Some(existing.as_os_str()), manifest), Some(existing));

        let missing = std::env::temp_dir().join(format!("zuno-dev-res-missing-{}", std::process::id()));
        assert_eq!(resolve_dev_resources_dir(Some(missing.as_os_str()), manifest), None);
    }
}
