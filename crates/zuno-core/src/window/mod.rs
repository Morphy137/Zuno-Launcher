//! Top-level app windows: which app a window belongs to ([`identity`], pure), the Win32 queries
//! behind it ([`desktop`]) and the open app windows with their identities ([`tracker`]). Shared
//! by the dock's running indicators and set placement.

#[cfg(windows)]
pub mod desktop;
pub mod identity;
#[cfg(windows)]
pub mod tracker;
