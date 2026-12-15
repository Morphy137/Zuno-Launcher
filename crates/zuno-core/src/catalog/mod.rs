//! App catalog: the Start "All apps" list read from `shell:AppsFolder`, cached on disk and kept
//! fresh without polling. Heavy shell work (scan + icons) runs in a short-lived helper process.

pub mod cache;
pub mod lookup;
pub mod model;

#[cfg(windows)]
pub mod helper;
#[cfg(windows)]
pub(crate) mod icons;
#[cfg(windows)]
mod scan;
#[cfg(windows)]
pub mod watch;

pub use cache::{CatalogCache, ICON_SIZES, SCHEMA_VERSION, Snapshot};
pub use model::{AppKind, CatalogApp, LinkTarget, SHELL_PREFIX};
