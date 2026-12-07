//! Top-level app windows: which app a window belongs to ([`identity`], pure) and the Win32
//! queries behind it ([`desktop`]). Shared by the dock's running indicators and set placement.

#[cfg(windows)]
pub mod desktop;
pub mod identity;
