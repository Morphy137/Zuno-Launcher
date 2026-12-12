//! The network layer widgets share: an HTTP client over WinHTTP and secrets in Windows
//! Credential Manager. Nothing here runs by itself; a widget calls it only while it is placed.

pub mod backoff;
pub mod cache;
#[cfg(windows)]
pub mod credentials;
pub mod http;
pub mod time;
